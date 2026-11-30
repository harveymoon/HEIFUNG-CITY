//! [r23-life] Tests of the life cycle: ages follow the calendar, workers
//! retire, the young come of age, the dead free their home and job, babies
//! are born into the household, grown children move out.

use super::*;
use crate::citizens::{LifeStage, PENSION};
use crate::life::*;
use crate::market::{Business, BusinessKind};
use crate::world::test_util::{lot_near, square};

fn town() -> World {
    let mut w = World::new(WorldConfig { emergencies: false, society: false, half_extent: 1500.0, commute_min_pop: 0, landscape: crate::landscape::LandscapeParams::flat(), ..WorldConfig::test_town() });
    w.add_road(&[Vec2::new(-1300.0, 0.0), Vec2::new(1300.0, 0.0)], 1, 1);
    w.add_zone(square(1000.0, 10.0, 190.0), LandUse::Residential);
    w.add_zone(square(800.0, 10.0, 190.0), LandUse::Commercial);
    w
}

fn building(w: &mut World, at: Vec2, lu: LandUse) -> BuildingId {
    let l = lot_near(w, at, lu);
    w.build_on(l);
    let id = w.lots[l].building.unwrap();
    w.finish_construction(id);
    id
}

fn shop(w: &mut World) -> BuildingId {
    let id = building(w, Vec2::new(900.0, 20.0), LandUse::Commercial);
    let b = &mut w.buildings[id];
    b.units.clear();
    b.jobs = 10;
    b.workers.clear();
    b.business = Some(Business::new(BusinessKind::GadgetShop, 10));
    id
}

/// A household at `home` of people of these ages (seeds from `seed`).
fn family(w: &mut World, home: BuildingId, ages: &[u8], seed: u64) -> (HouseholdId, Vec<CitizenId>) {
    let hid = w.households.insert(Household { members: Vec::new(), home: Some(home), money: 500.0, groceries: 5.0, rent_stress_days: 0, moved_day: 0, notice: None });
    w.buildings[home].households.push(hid);
    let pos = w.job_spot(home).unwrap();
    let mut ids = Vec::new();
    for (i, &age) in ages.iter().enumerate() {
        let s = seed + i as u64;
        let mut c = Citizen::newcomer(format!("Kim{i} Test"), s, age, Some(home), Some(hid), pos, 0);
        c.income = match LifeStage::of_age(age) {
            LifeStage::Child => 0.0,
            LifeStage::Adult => GIG_INCOME,
            LifeStage::Retiree => PENSION,
        };
        let id = w.citizens.insert(c);
        w.households[hid].members.push(id);
        w.buildings[home].residents.push(id);
        ids.push(id);
    }
    (hid, ids)
}

fn next_day(w: &mut World) {
    w.clock.tick += 1440;
}

#[test]
fn ages_follow_the_calendar_and_workers_retire() {
    let mut w = town();
    let home = building(&mut w, Vec2::new(1100.0, 20.0), LandUse::Residential);
    let job = shop(&mut w);
    let (_, ids) = family(&mut w, home, &[66, 17], 11);
    let (old, kid) = (ids[0], ids[1]);
    w.assign_job(old, job);
    w.fill_birth_days();
    // Nobody's age changes the day their birth day is filled in.
    assert_eq!((w.citizens[old].age, w.citizens[kid].age), (66, 17));
    for _ in 0..DAYS_PER_YEAR {
        next_day(&mut w);
        w.age_everyone(w.clock.day());
    }
    let (o, k) = (&w.citizens[old], &w.citizens[kid]);
    assert_eq!((o.age, k.age), (67, 18), "a year of game days later, a year older");
    assert_eq!(o.work, None, "the 67-year-old retired");
    assert_eq!(o.income, PENSION);
    assert!(!w.buildings[job].workers.contains(&old));
    // The 18-year-old is a grown-up: looking for work on gig money, or in
    // further study on part-time pay until 22.
    assert!(k.income > 0.0 && (k.can_work() || k.studies_until == STUDY_UNTIL), "{} {}", k.income, k.studies_until);
    let l = &w.society.life.today;
    assert_eq!((l.retired, l.came_of_age), (1, 1));
}

#[test]
fn old_saves_get_birth_days_from_their_ages() {
    let mut w = town();
    let home = building(&mut w, Vec2::new(1100.0, 20.0), LandUse::Residential);
    let (_, ids) = family(&mut w, home, &[40, 38, 9], 5);
    w.clock.tick = 82 * 1440;
    for &c in &ids {
        w.citizens[c].born_day = None;
    }
    w.fill_birth_days();
    for &c in &ids {
        let c = &w.citizens[c];
        assert_eq!(age_on(c.born_day.unwrap(), w.clock.day()), c.age);
    }
}

#[test]
fn the_dead_leave_home_and_job_and_orphans_go_to_family() {
    let mut w = town();
    let home = building(&mut w, Vec2::new(1100.0, 20.0), LandUse::Residential);
    let job = shop(&mut w);
    let (hid, ids) = family(&mut w, home, &[45, 47, 10], 21);
    w.assign_job(ids[0], job);
    w.citizens[ids[0]].savings = 30.0;
    let purse = w.households[hid].money;
    w.die(ids[0], DeathCause::Natural);
    assert!(!w.citizens.contains_key(ids[0]));
    assert!(!w.buildings[job].workers.contains(&ids[0]), "the job is free");
    assert!(!w.buildings[home].residents.contains(&ids[0]));
    assert!((w.households[hid].money - (purse + 30.0)).abs() < 0.01, "pocket money to the family");
    assert_eq!(w.households[hid].members.len(), 2);
    // The last grown-up dies: the child goes to family out of town and the
    // home is free.
    w.die(ids[1], DeathCause::Untreated);
    assert!(!w.citizens.contains_key(ids[2]));
    assert!(!w.households.contains_key(hid));
    assert!(w.buildings[home].households.is_empty() && w.buildings[home].residents.is_empty());
    let l = &w.society.life.today;
    assert_eq!((l.deaths_total(), l.orphans_left), (2, 1));
}

#[test]
fn a_baby_is_born_into_the_household() {
    let mut w = town();
    let home = building(&mut w, Vec2::new(1100.0, 20.0), LandUse::Residential);
    let (hid, ids) = family(&mut w, home, &[29, 31], 31);
    w.fill_birth_days();
    w.born(hid, home, &[(ids[0], 29), (ids[1], 31)], w.clock.day());
    let hh = &w.households[hid];
    assert_eq!(hh.members.len(), 3);
    let baby = &w.citizens[hh.members[2]];
    assert_eq!((baby.age, baby.home, baby.stage()), (0, Some(home), LifeStage::Child));
    assert!(baby.name.ends_with("Test"), "the family name: {}", baby.name);
    assert!(w.buildings[home].residents.contains(&hh.members[2]));
    // Births come at about the real rate: couples of 30 for a game year.
    let mut w = town();
    // (Births only need a home to be born in: the households share one.)
    let home = building(&mut w, Vec2::new(1100.0, 20.0), LandUse::Residential);
    for i in 0..40 {
        family(&mut w, home, &[30, 31], 100 + i * 7);
    }
    w.fill_birth_days();
    for _ in 0..DAYS_PER_YEAR * 10 {
        next_day(&mut w);
        let d = w.clock.day();
        w.births(d);
    }
    let born = w.society.life.today.births;
    assert!((5..=60).contains(&born), "about 40 couples x 10 years x ~0.09 a year, damped as children come: {born}");
}

#[test]
fn grown_children_with_work_move_out_when_a_home_is_free() {
    let mut w = town();
    let home = building(&mut w, Vec2::new(1100.0, 20.0), LandUse::Residential);
    let _free = building(&mut w, Vec2::new(1000.0, 60.0), LandUse::Residential);
    let job = shop(&mut w);
    let (hid, ids) = family(&mut w, home, &[52, 50, 24], 41);
    w.assign_job(ids[2], job);
    w.fill_birth_days();
    let keep = Default::default();
    let mut days = 0;
    while w.citizens[ids[2]].household == Some(hid) && days < 40 {
        next_day(&mut w);
        let d = w.clock.day();
        w.move_outs(d, &keep);
        days += 1;
    }
    let c = &w.citizens[ids[2]];
    assert_ne!(c.household, Some(hid), "moved out within {days} days");
    let new = c.household.unwrap();
    assert_eq!(w.households[new].members, vec![ids[2]]);
    assert_eq!(w.households[hid].members.len(), 2);
    assert!(c.home.is_some_and(|h| w.buildings[h].households.contains(&new)));
    assert_eq!(w.society.life.today.moved_out, 1);
}
