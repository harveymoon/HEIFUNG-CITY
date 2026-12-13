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
    b.put_business(Some(Business::new(BusinessKind::GadgetShop, 10)));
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
    // Their own child (an adult, so set here as the arrival would have).
    w.citizens[ids[2]].parents = vec![ids[0], ids[1]];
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

#[test]
fn couples_are_not_parent_and_child() {
    let mut w = town();
    let home = building(&mut w, Vec2::new(1100.0, 20.0), LandUse::Residential);
    let _free = building(&mut w, Vec2::new(1000.0, 60.0), LandUse::Residential);
    let job = shop(&mut w);
    // A couple 22 years apart, the younger working; a family with a child.
    let (hid, couple) = family(&mut w, home, &[50, 28], 61);
    w.assign_job(couple[1], job);
    let (_, fam) = family(&mut w, home, &[40, 37, 10], 71);
    w.fill_birth_days();
    assert!(w.citizens[couple[0]].parents.is_empty() && w.citizens[couple[1]].parents.is_empty(), "adults are never linked by age");
    assert_eq!(w.citizens[fam[2]].parents, vec![fam[0], fam[1]], "a child arriving with a family has its parents");
    assert!(w.citizens[fam[0]].parents.is_empty() && w.citizens[fam[1]].parents.is_empty());
    let keep = Default::default();
    for _ in 0..DAYS_PER_YEAR * 20 {
        next_day(&mut w);
        let d = w.clock.day();
        w.move_outs(d, &keep);
    }
    assert_eq!(w.citizens[couple[1]].household, Some(hid), "a couple never splits as moving out");
    assert_eq!(w.society.life.today.moved_out, 0);
}

#[test]
fn babies_only_to_couples_not_to_people_alone_or_kin() {
    let mut w = town();
    let home = building(&mut w, Vec2::new(1100.0, 20.0), LandUse::Residential);
    for i in 0..30 {
        // On their own (a dorm room, a flat).
        family(&mut w, home, &[24], 200 + i * 5);
        // A parent and grown child 15 years apart.
        let (_, ids) = family(&mut w, home, &[45, 30], 400 + i * 5);
        w.citizens[ids[1]].parents = vec![ids[0]];
        // Grown siblings with their (older) parent.
        let (_, ids) = family(&mut w, home, &[62, 30, 28], 600 + i * 5);
        w.citizens[ids[1]].parents = vec![ids[0]];
        w.citizens[ids[2]].parents = vec![ids[0]];
    }
    w.fill_birth_days();
    for _ in 0..DAYS_PER_YEAR * 10 {
        next_day(&mut w);
        let d = w.clock.day();
        w.births(d);
    }
    assert_eq!(w.society.life.today.births, 0);
}

#[test]
fn the_dead_leave_no_record_pointing_at_them() {
    use crate::estate::{Owner, OwnerKind};
    use crate::services::{IncidentKind, Outcome};
    let mut w = town();
    let home = building(&mut w, Vec2::new(1100.0, 20.0), LandUse::Residential);
    let job = shop(&mut w);
    let (hid, ids) = family(&mut w, home, &[99, 99, 99, 99], 81);
    let (owner, founder, shopkeeper, other) = (ids[0], ids[1], ids[2], ids[3]);
    let (owning, hh) = family(&mut w, home, &[99, 99], 91);
    let day = w.clock.day() as u32;
    for kind in [OwnerKind::Person { citizen: owner }, OwnerKind::Company { founder }, OwnerKind::Household { household: owning }] {
        w.estate.owners.insert(Owner { name: "Test".into(), kind, properties: Vec::new(), spent: 0.0, since_day: day, income_day: 0.0, earned: 0.0, money: 0.0, rent_today: 0.0, rent_yesterday: 0.0, livery: None, history: Vec::new(), grown: false });
    }
    w.buildings[job].business_mut().unwrap().owner = Some(shopkeeper);
    w.fill_birth_days();
    // Illness never kills an owner (no heirs yet), as old age doesn't.
    for p in [owner, founder, shopkeeper, hh[0], hh[1]] {
        for _ in 0..20 {
            let id = w.open_incident(IncidentKind::Medical, home, Some(p), None, 0);
            assert!(matches!(w.medical_fate(id, Outcome::Recovered), Outcome::Recovered));
        }
    }
    // Anyone else can: helped late, they die on the way in, take no bed
    // and the household pays no bill.
    let mut died = false;
    for _ in 0..40 {
        let id = w.open_incident(IncidentKind::Medical, home, Some(other), None, 0);
        let inc = w.services.incident_mut(id).unwrap();
        inc.reported = Some(inc.started);
        inc.arrived = Some(inc.started + 200);
        let purse = w.households[hid].money;
        let beds = w.services.admissions.len();
        w.admit(id, other, home);
        if w.society.life.pending.iter().any(|p| p.0 == other) {
            assert_eq!(w.households[hid].money, purse, "no bill for the dead");
            assert_eq!(w.services.admissions.len(), beds, "no bed for the dead");
            died = true;
            break;
        }
    }
    assert!(died, "a 99-year-old reached 3 hours late can die of it");
    w.settle_deaths();
    assert!(!w.citizens.contains_key(other));
    // Old age for a season and more: the rest live on, nothing points at
    // the dead.
    for _ in 0..60 {
        next_day(&mut w);
        w.daily_life();
    }
    for p in [owner, founder, shopkeeper, hh[0], hh[1]] {
        assert!(w.citizens.contains_key(p), "owners live on");
    }
    for o in w.estate.owners.values() {
        match o.kind {
            OwnerKind::Person { citizen } | OwnerKind::Elite { citizen } => assert!(w.citizens.contains_key(citizen)),
            OwnerKind::Company { founder } | OwnerKind::Builder { founder } => assert!(w.citizens.contains_key(founder)),
            OwnerKind::Household { household } => assert!(w.households.contains_key(household)),
            _ => {}
        }
    }
    for b in w.buildings.values() {
        assert!(b.business().and_then(|x| x.owner).is_none_or(|o| w.citizens.contains_key(o)));
        assert!(b.residents.iter().chain(&b.workers).all(|c| w.citizens.contains_key(*c)));
        assert!(b.households.iter().all(|h| w.households.contains_key(*h)));
    }
    for h in w.households.values() {
        assert!(h.members.iter().all(|c| w.citizens.contains_key(*c)));
    }
    assert!(w.citizens.values().all(|c| c.household.is_none_or(|h| w.households.contains_key(h))));
    assert!(w.society.life.today.deaths_total() + w.society.life.total.deaths_total() >= 1);
}

/// [r37-people] (audit #6) Two singles paired at midnight are a couple like
/// one made by a talk: partners both ways, one household (the mover's debt
/// and groceries come along, their old home is let go), and the household's
/// babies are theirs. Gaps past `PAIR_AGE_GAP` never pair, nor does
/// someone with a partner elsewhere.
#[test]
fn singles_paired_at_midnight_are_partners_in_one_household() {
    let mut w = town();
    let home = building(&mut w, Vec2::new(1100.0, 20.0), LandUse::Residential);
    let flat = building(&mut w, Vec2::new(1000.0, 60.0), LandUse::Residential);
    let (ha, a) = family(&mut w, home, &[30], 900);
    let (hb, b) = family(&mut w, flat, &[33], 905);
    w.households[hb].money = -40.0;
    w.households[hb].groceries = 3.0;
    w.fill_birth_days();
    assert!(crate::life::may_pair(30, 33) && !crate::life::may_pair(30, 30 + PAIR_AGE_GAP + 1) && !crate::life::may_pair(17, 20));
    let keep = Default::default();
    let mut days = 0;
    // Both must look on the same night (a small daily chance each).
    while w.citizens[b[0]].household != Some(ha) && days < 40_000 {
        next_day(&mut w);
        let d = w.clock.day();
        w.pair_ups(d, &keep);
        days += 1;
    }
    assert_eq!(w.citizens[b[0]].household, Some(ha), "paired within {days} days");
    assert_eq!(w.social.circles[&a[0]].partner(), Some(b[0]));
    assert_eq!(w.social.circles[&b[0]].partner(), Some(a[0]));
    assert!(!w.households.contains_key(hb) && !w.buildings[flat].residents.contains(&b[0]));
    assert!((w.households[ha].money - 460.0).abs() < 0.01, "the debt came along: {}", w.households[ha].money);
    assert!((w.households[ha].groceries - 8.0).abs() < 0.01);
    assert_eq!(w.society.life.today.couples, 1);
}

/// [r37-merge] A household's couple for births: its partners when it has
/// them; else the age guess, passing over only someone whose partner lives
/// elsewhere (parents from before partner ties, living with a grown child
/// courting outside, are still a couple).
#[test]
fn the_birth_age_guess_passes_over_only_those_partnered_elsewhere() {
    let mut w = town();
    let home = building(&mut w, Vec2::new(1100.0, 20.0), LandUse::Residential);
    let flat = building(&mut w, Vec2::new(1000.0, 60.0), LandUse::Residential);
    let (_, fam) = family(&mut w, home, &[40, 42, 30], 910);
    let (_, out) = family(&mut w, flat, &[31], 915);
    let people = |w: &World| fam.iter().map(|c| (*c, w.citizens[*c].age)).collect::<Vec<_>>();
    let pick = |w: &World| w.birth_couple(&people(w)).map(|c| [c[0].0, c[1].0]);
    // Nobody paired: the first two within fifteen years.
    assert_eq!(pick(&w), Some([fam[0], fam[1]]));
    // The 40-year-old's partner lives elsewhere: the guess skips them only.
    w.pair_off(fam[0], out[0]);
    assert_eq!(pick(&w), Some([fam[1], fam[2]]));
    // Partners living here are the couple.
    w.pair_off(fam[1], fam[2]);
    let c = pick(&w).expect("the partners");
    assert!(c.contains(&fam[1]) && c.contains(&fam[2]));
}
