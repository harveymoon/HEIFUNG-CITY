//! [r23-market] Tests of liveability (GAP-5) and the rent and wage markets
//! (GAP-8).

use super::liveability::*;
use super::*;
use crate::citizens::{Citizen, Household, HouseholdId};
use crate::world::test_util::{lot_near, square};

fn town() -> World {
    World::new(WorldConfig { emergencies: false, society: false, half_extent: 1500.0, commute_min_pop: 0, landscape: crate::landscape::LandscapeParams::flat(), ..WorldConfig::test_town() })
}

fn street() -> World {
    let mut w = town();
    w.add_road(&[Vec2::new(-1300.0, 0.0), Vec2::new(1300.0, 0.0)], 1, 1);
    w.add_zone(square(1000.0, 10.0, 190.0), LandUse::Residential);
    w.add_zone(square(-1000.0, 10.0, 190.0), LandUse::Residential);
    w.add_zone(square(0.0, 10.0, 190.0), LandUse::Commercial);
    w
}

fn building(w: &mut World, at: Vec2, lu: LandUse) -> BuildingId {
    let l = lot_near(w, at, lu);
    w.build_on(l);
    let id = w.lots[l].building.unwrap();
    w.finish_construction(id);
    id
}

fn household(w: &mut World, home: BuildingId, seed: u64, mood: f32) -> HouseholdId {
    let pos = w.job_spot(home).unwrap();
    let hid = w.households.insert(Household { members: Vec::new(), home: Some(home), money: 500.0, groceries: 5.0, rent_stress_days: 0, moved_day: 0, notice: None });
    let mut c = Citizen::newcomer(format!("Test {seed}"), seed, 30, Some(home), Some(hid), pos, 0);
    c.mood = mood;
    c.income = 200.0;
    let id = w.citizens.insert(c);
    w.households[hid].members.push(id);
    w.buildings[home].residents.push(id);
    w.buildings[home].households.push(hid);
    hid
}

#[test]
fn empty_homes_get_cheaper_and_full_ones_dearer_within_bounds() {
    let mut w = street();
    let empty = building(&mut w, Vec2::new(1000.0, 30.0), LandUse::Residential);
    let full = building(&mut w, Vec2::new(-1000.0, 30.0), LandUse::Residential);
    for (b, t) in [(empty, Tier::High), (full, Tier::Low)] {
        let x = &mut w.buildings[b];
        x.tier = t;
        x.homes = 4;
        x.update_rent(0.5);
    }
    for i in 0..4 {
        household(&mut w, full, 10 + i, 0.8);
    }
    let (r0_empty, r0_full) = (w.buildings[empty].rent, w.buildings[full].rent);
    w.daily_liveability();
    assert!(w.buildings[empty].rent < r0_empty, "an empty high-tier block gets cheaper");
    assert!(w.buildings[full].rent > r0_full, "a full block gets dearer");
    // A step a day at most, and bounded however long it lasts.
    assert!(w.buildings[empty].rent >= r0_empty * (1.0 - RENT_STEP_DOWN) - 1e-3);
    for _ in 0..100 {
        w.daily_liveability();
    }
    assert!((w.buildings[empty].rent_adj - RENT_ADJ_MIN).abs() < 1e-4);
    assert!((w.buildings[full].rent_adj - RENT_ADJ_MAX).abs() < 1e-4);
    assert!((w.buildings[empty].rent - r0_empty * (1.0 + RENT_ADJ_MIN)).abs() < 0.01 * r0_empty);
    assert!(w.liveability.vacancy[Tier::High.index()] > 0.99 && w.liveability.vacancy[Tier::Low.index()] < 0.01);
}

#[test]
fn wages_rise_while_jobs_go_unfilled_and_stay_bounded() {
    let mut w = street();
    let shop = building(&mut w, Vec2::new(0.0, 30.0), LandUse::Commercial);
    w.buildings[shop].jobs = 10;
    w.buildings[shop].workers.clear();
    let base = w.buildings[shop].wage();
    w.economy.unemployed = 0;
    w.economy.working_age = 100;
    w.daily_liveability();
    assert!(w.buildings[shop].wage() > base, "a short-handed sector pays more");
    for _ in 0..200 {
        w.daily_liveability();
    }
    assert!((w.buildings[shop].wage() - base * (1.0 + wage_adj_max(LandUse::Commercial))).abs() < 1e-2 * base);
    // Many out of work: pay comes back down, never under the floor.
    w.economy.unemployed = 60;
    for _ in 0..400 {
        w.daily_liveability();
    }
    assert!(w.buildings[shop].wage() >= base * (1.0 + WAGE_ADJ_MIN) - 1e-3);
    assert!(w.buildings[shop].wage() < base);
}

#[test]
fn a_household_unhappy_for_days_leaves_and_says_why() {
    let mut w = street();
    let home = building(&mut w, Vec2::new(1000.0, 30.0), LandUse::Residential);
    w.buildings[home].homes = 1;
    let hid = household(&mut w, home, 7, 0.0);
    let nice = building(&mut w, Vec2::new(-1000.0, 30.0), LandUse::Residential);
    w.buildings[nice].homes = 1;
    w.buildings[nice].place = Some([1.0; 4]);
    let happy = household(&mut w, nice, 8, 0.9);
    // A smoky, unsafe, unserved spot: the place is poor as well as the mood.
    w.buildings[home].place = Some([0.0, 0.0, 0.0, 0.0]);
    let mut gone = false;
    for d in 0..60u64 {
        w.clock.tick = (d + 10) * 1440;
        w.live_and_markets();
        if !w.households.contains_key(hid) {
            gone = true;
            break;
        }
    }
    assert!(gone, "the unhappy household left within weeks: unhappy days {:?}, parts {:?}, moved {}", w.liveability.unhappy_days, w.households.get(hid).map(|h| w.household_live_parts(hid, h.home.unwrap())), w.liveability.moved_better);
    assert!(w.households.contains_key(happy), "a happy one stays");
    assert_eq!(w.economy.left_for(crate::economy::LeaveReason::Unhappy), 1);
    assert_eq!(w.liveability.left_unhappy_total(), 1);
}

#[test]
fn a_better_place_draws_people_and_old_saves_pull_one() {
    assert_eq!(Liveability::default().pull_or_one(), 1.0);
    let mut parts = [None; LiveFactor::COUNT];
    parts[LiveFactor::Mood.index()] = Some(0.2);
    parts[LiveFactor::Safety.index()] = Some(0.9);
    assert_eq!(worst_of(&parts), LiveFactor::Mood);
    assert_eq!(best_place_of(&parts), LiveFactor::Safety);
    let mut w = street();
    let good = building(&mut w, Vec2::new(1000.0, 30.0), LandUse::Residential);
    w.buildings[good].place = Some([1.0; 4]);
    assert!(w.place_score(good, false) > 0.99);
    let bad = building(&mut w, Vec2::new(-1000.0, 30.0), LandUse::Residential);
    w.buildings[bad].place = Some([0.0; 4]);
    assert!(w.place_score(bad, false) < 0.01);
    // Unchanged save format: the old 4-reason tally still reads.
    let e: crate::economy::Economy = Default::default();
    assert_eq!(e.emigrated_by.len(), crate::economy::LeaveReason::SAVED);
}

#[test]
fn nobody_moves_into_a_home_nobody_can_walk_to() {
    let mut w = street();
    let cut = building(&mut w, Vec2::new(1000.0, 30.0), LandUse::Residential);
    let ok = building(&mut w, Vec2::new(-1000.0, 30.0), LandUse::Residential);
    for b in [cut, ok] {
        w.buildings[b].tier = Tier::Low;
        w.buildings[b].homes = 4;
        w.buildings[b].rent = 1.0;
    }
    let lot = w.buildings[cut].lot;
    w.connectivity.walk_cut.insert(lot);
    for _ in 0..20 {
        assert_eq!(w.choose_home(500.0, None, false), Some(ok));
    }
}

#[test]
fn market_pay_stays_under_city_pay_and_reaches_people_already_in_work() {
    for lu in WAGE_SECTORS {
        let top = Building::base_wage(lu) * (1.0 + wage_adj_max(lu));
        assert!(top < Building::base_wage(LandUse::Civic), "{lu:?} pays {top} at most, under the city's pay");
        assert!(wage_adj_max(lu) > 0.0);
    }
    let mut w = street();
    let shop = building(&mut w, Vec2::new(0.0, 30.0), LandUse::Commercial);
    let home = building(&mut w, Vec2::new(1000.0, 30.0), LandUse::Residential);
    let hid = household(&mut w, home, 3, 0.5);
    let c = w.households[hid].members[0];
    w.citizens[c].work = Some(shop);
    w.buildings[shop].workers.push(c);
    w.daily_services();
    let before = w.citizens[c].income;
    w.buildings[shop].wage_adj = 0.05;
    w.daily_services();
    let after = w.citizens[c].income;
    assert!((after / before - 1.05).abs() < 1e-3, "a worker hired before the rise gets it at the next midnight: {before} -> {after}");
}

#[test]
fn a_home_that_changes_tier_starts_its_rent_markup_again() {
    let mut w = street();
    let b = building(&mut w, Vec2::new(1000.0, 30.0), LandUse::Residential);
    w.buildings[b].tier = Tier::Low;
    w.buildings[b].homes = 4;
    for _ in 0..20 {
        w.daily_liveability();
    }
    assert!(w.buildings[b].rent_adj < -0.1, "empty: its rent fell");
    w.buildings[b].tier = Tier::Mid;
    w.daily_liveability();
    assert!(w.buildings[b].rent_adj > -0.05, "upgraded: markup from scratch, one day's step at most ({})", w.buildings[b].rent_adj);
}

#[test]
fn mood_mends_toward_rest_and_settles_by_how_bad_home_is() {
    // A home that costs a little mood each night settles above 0; a worse
    // one lower; with nothing wrong it climbs back to the rest.
    let settle = |nuisance: f32| {
        let mut m = 0.0f32;
        for _ in 0..400 {
            m = (m - nuisance).max(0.0);
            m = (m + home_mood_step(m, false)).clamp(0.0, 1.0);
        }
        m
    };
    let (none, mild, bad) = (settle(0.0), settle(0.02), settle(0.04));
    assert!(none > MOOD_REST - 0.01, "{none}");
    assert!(mild > 0.25 && mild < none, "{mild}");
    assert!(bad > 0.05 && bad < mild, "{bad}");
    assert!(home_mood_step(0.9, false) > 0.0 && home_mood_step(0.3, true) < 0.0);
}

/// [r25-commute] The commute part reads the measured minutes of the trip
/// to work once one from this home to this job has been timed; until then
/// (and after a move or a new job) the straight line, as before.
#[test]
fn the_commute_part_is_the_measured_trip_to_work() {
    assert_eq!(commute_part_of(20.0), 1.0);
    assert_eq!(commute_part_of(COMMUTE_FINE_MIN), 1.0);
    assert!((commute_part_of((COMMUTE_FINE_MIN + COMMUTE_BAD_MIN) * 0.5) - 0.5).abs() < 1e-5);
    assert_eq!(commute_part_of(COMMUTE_BAD_MIN), 0.0);
    assert_eq!(commute_part_of(900.0), 0.0);
    let mut w = street();
    let home = building(&mut w, Vec2::new(1000.0, 30.0), LandUse::Residential);
    let far = building(&mut w, Vec2::new(-1000.0, 30.0), LandUse::Residential);
    let job = building(&mut w, Vec2::new(0.0, 30.0), LandUse::Commercial);
    let hid = household(&mut w, home, 7, 0.6);
    let id = w.households[hid].members[0];
    w.citizens[id].work = Some(job);
    let part = |w: &World| w.household_live_parts(hid, w.households[hid].home.unwrap())[LiveFactor::Commute.index()].unwrap();
    // Not timed yet: a kilometre off as the crow flies is full marks.
    assert!(part(&w) > 0.95, "by distance: {}", part(&w));
    // Timed at two hours door to door: it counts.
    let key = w.wheels_key(id);
    w.citizens[id].commute.note_work_trip_between(120, key);
    assert!((part(&w) - commute_part_of(120.0)).abs() < 1e-5, "by minutes: {}", part(&w));
    assert!(part(&w) < 0.5);
    // A save from before (no key): the minutes it holds are believed.
    w.citizens[id].commute.work_key = 0;
    assert!((part(&w) - commute_part_of(120.0)).abs() < 1e-5);
    w.citizens[id].commute.work_key = key;
    // Moved: those minutes were another trip's.
    w.move_household(hid, far, "Moved to {}.");
    assert_ne!(w.wheels_key(id), key);
    assert_eq!(w.citizens[id].commute.work_minutes_between(w.wheels_key(id)), 0);
    assert!(part(&w) > 0.95, "by distance again after the move: {}", part(&w));
    // And the first trip from the new home is taken as it is.
    let key = w.wheels_key(id);
    w.citizens[id].commute.note_work_trip_between(30, key);
    assert_eq!(w.citizens[id].commute.work_minutes, 30, "not averaged into the old home's 120");
    assert_eq!(part(&w), 1.0);
}
