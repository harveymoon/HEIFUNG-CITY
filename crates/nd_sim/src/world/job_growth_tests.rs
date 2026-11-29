//! [r18-jobs] Tests of job-side growth: extensions built while the firm
//! trades, the commute in the job search and the home search, workers
//! taking nearer jobs, households moving nearer work, locals first.

use super::job_growth::*;
use super::*;
use crate::citizens::Citizen;
use crate::market::{Business, BusinessKind, DayBook};

fn square(x0: f32, y0: f32, size: f32) -> Vec<Vec2> {
    vec![Vec2::new(x0, y0), Vec2::new(x0 + size, y0), Vec2::new(x0 + size, y0 + size), Vec2::new(x0, y0 + size)]
}

fn town() -> World {
    World::new(WorldConfig { emergencies: false, society: false, half_extent: 1500.0, commute_min_pop: 0, landscape: crate::landscape::LandscapeParams::flat(), ..WorldConfig::test_town() })
}

fn lot_near(w: &World, p: Vec2, lu: LandUse) -> LotId {
    w.lots.iter().filter(|(_, l)| l.usable() && l.building.is_none() && l.land_use == lu).min_by(|a, b| a.1.center.distance(p).total_cmp(&b.1.center.distance(p))).map(|(id, _)| id).expect("a vacant lot")
}

/// A long street: homes and shops at the east end, shops at the west.
fn street() -> World {
    let mut w = town();
    w.add_road(&[Vec2::new(-1300.0, 0.0), Vec2::new(1300.0, 0.0)], 1, 1);
    w.add_zone(square(1000.0, 10.0, 190.0), LandUse::Residential);
    w.add_zone(square(800.0, 10.0, 190.0), LandUse::Commercial);
    w.add_zone(square(-1200.0, 10.0, 190.0), LandUse::Commercial);
    w.add_zone(square(-1200.0, -200.0, 190.0), LandUse::Residential);
    w
}

fn building(w: &mut World, at: Vec2, lu: LandUse) -> BuildingId {
    let l = lot_near(w, at, lu);
    w.build_on(l);
    let id = w.lots[l].building.unwrap();
    w.finish_construction(id);
    id
}

fn shop(w: &mut World, at: Vec2, kind: BusinessKind, jobs: u16) -> BuildingId {
    let id = building(w, at, LandUse::Commercial);
    let b = &mut w.buildings[id];
    b.tier = Tier::Mid;
    b.units.clear();
    b.jobs = jobs;
    b.workers.clear();
    b.business = Some(Business::new(kind, jobs));
    id
}

fn person(w: &mut World, home: BuildingId, seed: u64) -> CitizenId {
    let pos = w.job_spot(home).unwrap();
    let id = w.citizens.insert(Citizen::newcomer(format!("Test {seed}"), seed, 30, Some(home), None, pos, 0));
    w.buildings[home].residents.push(id);
    id
}

#[test]
fn the_job_search_takes_the_job_nearer_home() {
    let mut w = street();
    let home = building(&mut w, Vec2::new(1100.0, 20.0), LandUse::Residential);
    let near = shop(&mut w, Vec2::new(900.0, 20.0), BusinessKind::GadgetShop, 10);
    let far = shop(&mut w, Vec2::new(-1100.0, 20.0), BusinessKind::GadgetShop, 10);
    for b in w.buildings.keys().collect::<Vec<_>>() {
        if b != near && b != far {
            w.buildings[b].jobs = 0;
        }
    }
    let people: Vec<CitizenId> = (0..4).map(|i| person(&mut w, home, 100 + i)).collect();
    w.job_search();
    for p in &people {
        assert_eq!(w.citizens[*p].work, Some(near), "the shop down the road, not the one across town");
    }
    // Without a home to measure from, the least staffed is still first.
    assert_eq!(w.pick_job(), Some(far));
}

#[test]
fn a_worker_far_from_work_takes_a_free_job_near_home() {
    let mut w = street();
    let home = building(&mut w, Vec2::new(1100.0, 20.0), LandUse::Residential);
    let near = shop(&mut w, Vec2::new(900.0, 20.0), BusinessKind::GadgetShop, 4);
    let far = shop(&mut w, Vec2::new(-1100.0, 20.0), BusinessKind::GadgetShop, 40);
    // Many workers across town; about SWITCH_CHANCE of them look each day.
    let people: Vec<CitizenId> = (0..40).map(|i| person(&mut w, home, 300 + i)).collect();
    for p in &people {
        w.assign_job(*p, far);
    }
    for _ in 0..10 {
        w.clock.tick += 1440;
        w.commute_job_moves();
    }
    let moved: Vec<&CitizenId> = people.iter().filter(|p| w.citizens[**p].work == Some(near)).collect();
    assert_eq!(moved.len(), 4, "the near shop's four posts went to people from across town");
    assert_eq!(w.buildings[near].workers.len(), 4);
    assert_eq!(w.buildings[far].workers.len(), 36, "and they left the far one");
    assert_eq!(w.job_growth.job_moves_total, 4);
    // A worker already near work stays.
    let stays = person(&mut w, home, 999);
    w.assign_job(stays, near);
    w.buildings[near].jobs += 1;
    w.clock.tick += 1440;
    w.commute_job_moves();
    assert_eq!(w.citizens[stays].work, Some(near));
}

#[test]
fn a_busy_works_grows_a_floor_while_it_trades() {
    let mut w = street();
    let id = shop(&mut w, Vec2::new(900.0, 20.0), BusinessKind::GadgetShop, 0);
    {
        let b = &mut w.buildings[id];
        b.floors = 2;
        b.recompute_capacity();
        let jobs = b.jobs;
        b.workers = (0..jobs).map(|_| CitizenId::default()).collect();
        let z = b.business.as_mut().unwrap();
        z.days_open = 10;
        z.money = 50_000.0;
        z.books = vec![DayBook { revenue: 900.0, spend: 400.0 }; 3];
    }
    let jobs_before = w.buildings[id].jobs;
    assert_eq!(w.extension_room(id), Some(1), "full, paying and with room: it grows");
    assert!(w.start_extension(id));
    let b = &w.buildings[id];
    assert!(b.operating() && !b.business.as_ref().unwrap().closed, "open through the works");
    assert_eq!((b.floors, b.jobs), (2, jobs_before), "nothing added yet");
    assert!(b.business.as_ref().unwrap().money < 50_000.0, "the firm paid for it");
    assert_eq!(w.extension_room(id), None, "one at a time");
    // Not done before its days are up.
    w.clock.tick += EXTENSION_DAYS * 1440 - 10;
    w.extend_busy_firms();
    assert_eq!(w.buildings[id].floors, 2);
    w.clock.tick += 20;
    w.extend_busy_firms();
    let b = &w.buildings[id];
    assert_eq!(b.floors, 3, "a floor more");
    assert!(b.jobs > jobs_before, "and the jobs with it: {} -> {}", jobs_before, b.jobs);
    assert!(b.operating());
    assert_eq!(w.job_growth.extensions_done_total, 1);
    assert_eq!(b.extension.unwrap().done_total, 1);
    // Short-staffed, it does not grow.
    w.clock.tick += EXTENSION_COOLDOWN_DAYS * 1440;
    assert_eq!(w.extension_room(id), None, "the new posts are still to fill");
    // Survives a save and load (and a save without the field loads).
    let back = World::from_ron(&w.to_ron().unwrap()).unwrap();
    assert_eq!(back.buildings[id].extension, w.buildings[id].extension);
    assert_eq!(back.job_growth.extensions_done_total, 1);
}

#[test]
fn a_losing_or_half_staffed_firm_does_not_extend() {
    let mut w = street();
    let id = shop(&mut w, Vec2::new(900.0, 20.0), BusinessKind::GadgetShop, 6);
    {
        let b = &mut w.buildings[id];
        b.workers = (0..6).map(|_| CitizenId::default()).collect();
        let z = b.business.as_mut().unwrap();
        z.days_open = 10;
        z.money = 50_000.0;
        z.books = vec![DayBook { revenue: 300.0, spend: 400.0 }; 3];
    }
    assert_eq!(w.extension_room(id), None, "losing money");
    w.buildings[id].business.as_mut().unwrap().books = vec![DayBook { revenue: 900.0, spend: 400.0 }; 3];
    w.buildings[id].workers.truncate(3);
    assert_eq!(w.extension_room(id), None, "posts still open");
}

#[test]
fn a_household_moves_nearer_work_when_a_home_is_free() {
    let mut w = street();
    let far_home = building(&mut w, Vec2::new(-1100.0, -100.0), LandUse::Residential);
    let near_home = building(&mut w, Vec2::new(1100.0, 20.0), LandUse::Residential);
    for h in [far_home, near_home] {
        let b = &mut w.buildings[h];
        b.tier = Tier::Low;
        b.homes = 10;
        b.rent = 10.0;
    }
    let job = shop(&mut w, Vec2::new(900.0, 20.0), BusinessKind::GadgetShop, 10);
    let c = person(&mut w, far_home, 7);
    w.assign_job(c, job);
    let hid = w.households.insert(crate::citizens::Household { members: vec![c], home: Some(far_home), money: 500.0, groceries: 5.0, rent_stress_days: 0, moved_day: 0, notice: None });
    w.citizens[c].household = Some(hid);
    w.buildings[far_home].households.push(hid);
    let mut moved = false;
    for _ in 0..80 {
        w.clock.tick += 1440;
        w.job_growth.home_moves_today = 0;
        let income = w.household_income(hid).max(200.0);
        if w.commute_home_move(hid, income) {
            moved = true;
            break;
        }
    }
    assert!(moved, "it moved within a few weeks");
    assert_eq!(w.households[hid].home, Some(near_home));
    assert_eq!(w.citizens[c].home, Some(near_home));
    assert_eq!(w.job_growth.home_moves_total, 1);
    // [RS6] The workers' pass later in the day leaves the count for the report.
    w.commute_job_moves();
    assert_eq!(w.job_growth.home_moves_today, 1);
}

#[test]
fn the_towns_jobless_are_hired_before_newcomers() {
    let mut w = street();
    let home = building(&mut w, Vec2::new(1100.0, 20.0), LandUse::Residential);
    for b in w.buildings.keys().collect::<Vec<_>>() {
        w.buildings[b].jobs = 0;
    }
    let job = shop(&mut w, Vec2::new(900.0, 20.0), BusinessKind::GadgetShop, 2);
    w.buildings[home].homes = 40;
    w.buildings[home].rent = 1.0;
    // Two of the town's own out of work, two posts going.
    let locals: Vec<CitizenId> = (0..2).map(|i| person(&mut w, home, 50 + i)).collect();
    w.economy.unemployed = 2;
    w.economy.working_age = 2;
    let before: Vec<CitizenId> = w.citizens.keys().collect();
    for _ in 0..20 {
        w.immigrate();
    }
    let newcomers: Vec<CitizenId> = w.citizens.keys().filter(|c| !before.contains(c)).collect();
    assert!(!newcomers.is_empty(), "people still came");
    assert!(newcomers.iter().all(|c| w.citizens[*c].work != Some(job)), "no newcomer took the locals' posts");
    assert!(w.job_growth.newcomers_behind_locals_total > 0);
    w.job_search();
    for l in &locals {
        assert_eq!(w.citizens[*l].work, Some(job));
    }
}
