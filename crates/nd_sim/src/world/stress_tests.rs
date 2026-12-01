//! [r24-stress] Tests of stress in the world: the homes' noise, a person's
//! stress building and easing, a sick day spent at home, old saves.

use super::*;
use crate::citizens::{Citizen, Household, HouseholdId, TripMode};
use crate::mind::{Decision, Intent};
use crate::stress::Cause;
use crate::world::test_util::{lot_near, square};

fn street() -> World {
    let mut w = World::new(WorldConfig { emergencies: false, society: false, half_extent: 1500.0, commute_min_pop: 0, landscape: crate::landscape::LandscapeParams::flat(), ..WorldConfig::test_town() });
    w.add_road(&[Vec2::new(-1300.0, 0.0), Vec2::new(1300.0, 0.0)], 1, 1);
    w.add_zone(square(1000.0, 10.0, 190.0), LandUse::Residential);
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

fn person(w: &mut World, home: BuildingId, seed: u64) -> (CitizenId, HouseholdId) {
    let pos = w.job_spot(home).unwrap();
    let hid = w.households.insert(Household { members: Vec::new(), home: Some(home), money: 500.0, groceries: 5.0, rent_stress_days: 0, moved_day: 0, notice: None });
    let mut c = Citizen::newcomer(format!("Test {seed}"), seed, 30, Some(home), Some(hid), pos, 0);
    c.mood = 0.6;
    c.income = 100.0;
    c.inside = Some(home);
    c.activity = Activity::AtHome;
    let id = w.citizens.insert(c);
    w.households[hid].members.push(id);
    w.buildings[home].residents.push(id);
    w.buildings[home].households.push(hid);
    (id, hid)
}

#[test]
fn a_home_on_a_busy_street_is_loud_and_a_quiet_one_is_not() {
    let mut w = street();
    let home = building(&mut w, Vec2::new(1000.0, 30.0), LandUse::Residential);
    person(&mut w, home, 1);
    w.clock.tick = 2 * crate::clock::MINUTES_PER_DAY;
    w.road_log.remap(&w.roads);
    let quiet = w.measure_home_exposures()[&home];
    assert_eq!(quiet.road_db, 0.0, "no traffic, no road noise");
    // 12,000 vehicles a day along the whole street.
    let hour = (w.clock.tick / 60) as u32;
    for s in w.road_log.segs.iter_mut().filter(|s| s.ends.is_some()) {
        for h in hour - 24..hour {
            s.traffic.add(h, 500);
        }
    }
    let loud = w.measure_home_exposures()[&home];
    assert!(loud.road_db > crate::stress::ROAD_GUIDE, "a busy street at the front: {}", loud.road_db);
    assert!(loud.noise().0 > 0.0 && loud.noise().1 == Cause::RoadNoise);
}

#[test]
fn money_worries_build_stress_over_days_and_it_eases_when_they_end() {
    let mut w = street();
    let home = building(&mut w, Vec2::new(1000.0, 30.0), LandUse::Residential);
    let (id, _) = person(&mut w, home, 7);
    w.citizens[id].rent_stress_days = 6;
    w.citizens[id].savings = -3000.0;
    let mut levels = Vec::new();
    for _ in 0..10 {
        w.daily_stress();
        levels.push(w.citizens[id].stress.level);
    }
    assert!(levels.windows(2).all(|p| p[1] >= p[0]), "builds day by day: {levels:?}");
    assert!(levels[0] < 0.15, "not in one day: {}", levels[0]);
    let c = &w.citizens[id];
    assert!(c.stress.level > 0.3, "{levels:?}");
    let causes: Vec<Cause> = c.stress.causes().collect();
    assert!(causes.contains(&Cause::Debt) && causes.contains(&Cause::Rent), "{causes:?}");
    assert!(c.stress.line().is_some_and(|l| l.contains("debt")));
    assert!(c.mood < 0.6, "stress costs mood");
    assert!(w.stress.mean > 0.3 && w.stress.history.len() == 10);
    let high = c.stress.level;
    w.citizens[id].rent_stress_days = 0;
    w.citizens[id].savings = 500.0;
    for _ in 0..5 {
        w.daily_stress();
    }
    let l = w.citizens[id].stress.level;
    assert!(l < high && l > 0.1, "eases over days, not at once: {high} -> {l}");
}

#[test]
fn off_sick_they_stay_home_instead_of_going_to_work() {
    let mut w = street();
    let home = building(&mut w, Vec2::new(1000.0, 30.0), LandUse::Residential);
    let shop = building(&mut w, Vec2::new(0.0, 30.0), LandUse::Commercial);
    let (id, _) = person(&mut w, home, 3);
    w.citizens[id].work = Some(shop);
    w.citizens[id].stress.sick_day = w.clock.day() as u32 + 1;
    w.apply_decision(id, Decision { intent: Intent::GoWork, thought: String::new(), memory: None });
    let c = &w.citizens[id];
    assert!(!c.activity.is_traveling(), "stays in");
    assert_eq!(c.inside, Some(home));
    assert!(c.thought.contains("sick"));
    assert!(!c.stress.off_sick(w.clock.day() + 1), "only that day");
}

#[test]
fn a_calm_person_saves_no_stress_and_old_saves_load_calm() {
    let mut w = street();
    let home = building(&mut w, Vec2::new(1000.0, 30.0), LandUse::Residential);
    let (id, _) = person(&mut w, home, 5);
    let text = ron::to_string(&w.citizens[id]).unwrap();
    assert!(!text.contains("outing_day"), "calm: nothing written");
    let back: Citizen = ron::from_str(&text).unwrap();
    assert!(back.stress.is_calm());
    w.citizens[id].stress.level = 0.4;
    let text = ron::to_string(&w.citizens[id]).unwrap();
    let back: Citizen = ron::from_str(&text).unwrap();
    assert_eq!(back.stress.level, 0.4);
}

#[test]
fn the_trip_to_work_counts_only_from_home() {
    let mut c = crate::citizens::Commute::default();
    assert_eq!(c.shift_lead_between(0), 60, "unmeasured: an hour");
    c.note_work_trip(20);
    assert_eq!(c.work_minutes, 20);
    assert_eq!(c.shift_lead_between(0), 37);
    c.note_work_trip(60);
    assert_eq!(c.work_minutes, 30);
    c.work_minutes = 400;
    assert_eq!(c.shift_lead_between(0), crate::citizens::SHIFT_LEAD_MAX);
}

/// [r25-commute] The minutes of the trip to work belong to one home and
/// one job: a first trip after a move or a new job starts the measure
/// again; a save from before (no key) keeps what it measured.
#[test]
fn trip_minutes_start_again_after_a_move_or_a_new_job() {
    let mut c = crate::citizens::Commute::default();
    c.note_work_trip_between(200, 11);
    c.note_work_trip_between(100, 11);
    assert_eq!(c.work_minutes, 175, "same home and job: a running average");
    assert_eq!(c.work_minutes_between(11), 175);
    assert_eq!(c.work_minutes_between(12), 0, "another home or job: not measured");
    c.note_work_trip_between(20, 12);
    assert_eq!((c.work_minutes, c.work_key), (20, 12), "the first trip from the new home, as it is");
    // An old save: minutes without a key are kept and averaged on.
    let mut old = crate::citizens::Commute { work_minutes: 80, ..Default::default() };
    assert_eq!(old.work_minutes_between(12), 80);
    old.note_work_trip_between(40, 12);
    assert_eq!((old.work_minutes, old.work_key), (70, 12));
    let text = ron::to_string(&crate::citizens::Commute { work_minutes: 80, ..Default::default() }).unwrap();
    let text = text.replace("work_key:0,", "");
    assert!(!text.contains("work_key"), "as an old save has it: {text}");
    let back: crate::citizens::Commute = ron::from_str(&text).unwrap();
    assert_eq!((back.work_minutes, back.work_key), (80, 0));
}

/// [r25-commute] Stress reads the trip between this home and this job
/// only, and a trip begun out in the street is not "from home".
#[test]
fn a_trip_begun_away_from_the_door_is_not_from_home() {
    let mut w = street();
    let home = building(&mut w, Vec2::new(1000.0, 30.0), LandUse::Residential);
    let job = building(&mut w, Vec2::new(0.0, 30.0), LandUse::Commercial);
    let (id, _) = person(&mut w, home, 3);
    w.citizens[id].work = Some(job);
    let door = w.building_entrance(home).unwrap();
    w.note_left(id, home);
    w.citizens[id].pos = door;
    w.begin_trip(id, TripMode::Walk, 1000.0);
    assert!(w.citizens[id].commute.from_home, "at the door");
    w.citizens[id].commute.mode = None;
    // Half-way there the first way failed; the trip begun there was
    // timed from there and counted as the whole commute.
    w.citizens[id].pos = door + Vec2::new(-500.0, 0.0);
    w.begin_trip(id, TripMode::Walk, 500.0);
    assert!(!w.citizens[id].commute.from_home, "500 m down the street");
    // The day's reading takes the minutes of this home and job only.
    let key = w.wheels_key(id);
    w.citizens[id].commute.note_work_trip_between(150, key);
    let h = crate::stress::HomeExposure::default();
    assert_eq!(w.stress_day(id, &w.citizens[id], &h, 1).commute_min, 150.0);
    w.citizens[id].commute.work_key = key ^ 1;
    assert_eq!(w.stress_day(id, &w.citizens[id], &h, 1).commute_min, 0.0, "measured for another home or job");
}

/// [r25-commute] (fix pass) A journey to work begun again out in the
/// street (the first way failed) is timed whole, from the home's door to
/// the door of work: not from the restart (r24) and not dropped (r25).
#[test]
fn a_journey_to_work_begun_again_on_the_way_is_timed_from_home() {
    let mut w = street();
    let home = building(&mut w, Vec2::new(1000.0, 30.0), LandUse::Residential);
    let job = building(&mut w, Vec2::new(0.0, 30.0), LandUse::Commercial);
    let (id, _) = person(&mut w, home, 3);
    w.citizens[id].work = Some(job);
    w.clock.tick = 500;
    w.travel_to(id, Some(job), Purpose::Work);
    assert!(w.citizens[id].activity.is_traveling(), "set off: {:?}", w.citizens[id].activity);
    assert_eq!(w.citizens[id].trip_purpose(), Some(Purpose::Work));
    assert!(w.citizens[id].commute.from_home);
    assert_eq!(w.citizens[id].commute.journey_since, 500, "from the door, on leaving");
    // 40 minutes on, half-way, the way failed: they stand in the street
    // and set off again from there.
    w.clock.tick = 540;
    let door = w.building_entrance(home).unwrap();
    let c = &mut w.citizens[id];
    c.pos = Vec2::new(door.x - 500.0, door.y);
    c.prev_pos = c.pos;
    c.activity = Activity::Idle;
    c.commute.mode = None;
    w.travel_to(id, Some(job), Purpose::Work);
    assert!(w.citizens[id].activity.is_traveling());
    assert_eq!(w.citizens[id].commute.started, 540, "the trip itself is a new one");
    assert!(w.citizens[id].commute.from_home, "still the journey from home");
    assert_eq!(w.citizens[id].commute.journey_since, 500);
    // 30 minutes more to the door of work: 70 in all.
    w.clock.tick = 570;
    w.arrive(id);
    let c = &w.citizens[id];
    assert!(matches!(c.activity, Activity::Working), "{:?}", c.activity);
    assert_eq!(c.commute.last_minutes, 30, "the last trip");
    assert_eq!(c.work_trip_minutes(), 70, "the journey");
    assert_eq!(c.commute.journey_since, 0, "over");
    // Begun again in the street for somewhere else, it is no journey to
    // work any more; nor is one left over from another day.
    let mut w2 = street();
    let home = building(&mut w2, Vec2::new(1000.0, 30.0), LandUse::Residential);
    let job = building(&mut w2, Vec2::new(0.0, 30.0), LandUse::Commercial);
    let (id, _) = person(&mut w2, home, 3);
    w2.citizens[id].work = Some(job);
    w2.clock.tick = 500;
    w2.travel_to(id, Some(job), Purpose::Work);
    let door = w2.building_entrance(home).unwrap();
    let restart = |w: &mut World, to: BuildingId, purpose: Purpose| {
        let c = &mut w.citizens[id];
        c.pos = Vec2::new(door.x - 500.0, door.y);
        c.prev_pos = c.pos;
        c.activity = Activity::Idle;
        c.commute.mode = None;
        w.travel_to(id, Some(to), purpose);
    };
    w2.clock.tick = 500 + 2 * crate::clock::MINUTES_PER_DAY;
    restart(&mut w2, job, Purpose::Work);
    assert!(!w2.citizens[id].commute.from_home, "two days on: another day's trip");
    assert_eq!(w2.citizens[id].commute.journey_since, 0);
    w2.citizens[id].commute.journey_since = w2.clock.tick - 10;
    restart(&mut w2, home, Purpose::Home);
    assert!(!w2.citizens[id].commute.from_home, "going home is not the trip to work");
    assert_eq!(w2.citizens[id].commute.journey_since, 0);
}

/// [r25-commute] (fix pass) Every reader of the trip minutes takes them
/// for the home and job the person has now: stress, the lead before a
/// shift, the Commute map layer (`Citizen::work_trip_minutes`). And a save
/// from before the key takes the key of the home and job it loads with.
#[test]
fn every_reader_drops_the_old_trip_after_a_new_job_and_old_saves_take_a_key_on_load() {
    let mut w = street();
    let home = building(&mut w, Vec2::new(1000.0, 30.0), LandUse::Residential);
    let job = building(&mut w, Vec2::new(0.0, 30.0), LandUse::Commercial);
    let other = building(&mut w, Vec2::new(100.0, 30.0), LandUse::Commercial);
    assert_ne!(job, other);
    let (id, _) = person(&mut w, home, 3);
    w.citizens[id].work = Some(job);
    // As an old save has it: minutes, no key.
    w.citizens[id].commute.work_minutes = 100;
    assert_eq!(w.citizens[id].commute.work_key, 0);
    w.after_load();
    let key = w.wheels_key(id);
    assert_eq!(w.citizens[id].commute.work_key, key, "taken on load");
    assert_eq!(w.citizens[id].home_job_key(), key);
    assert_eq!(w.citizens[id].work_trip_minutes(), 100);
    assert_eq!(w.citizens[id].shift_lead(), 125);
    // A new job: the first one after loading is seen too.
    w.citizens[id].work = Some(other);
    assert_eq!(w.citizens[id].work_trip_minutes(), 0);
    assert_eq!(w.citizens[id].shift_lead(), 60, "unmeasured again: an hour");
    let h = crate::stress::HomeExposure::default();
    assert_eq!(w.stress_day(id, &w.citizens[id], &h, 1).commute_min, 0.0);
    // Someone with nothing measured takes no key (the first trip sets it).
    let (id2, _) = person(&mut w, home, 4);
    w.citizens[id2].work = Some(job);
    w.after_load();
    assert_eq!(w.citizens[id2].commute.work_key, 0);
}
