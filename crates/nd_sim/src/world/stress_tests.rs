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
    // [r25-realmin] Read in real minutes: 150 clock minutes at 4 s a tick.
    assert_eq!(w.stress_day(id, &w.citizens[id], &h, 1).commute_min, 10.0);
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
    w.as_old_save();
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

/// [r25-realmin] Commute stress reads real minutes: a trip of 105 clock
/// minutes is 7 real minutes (no strain), one of 900 clock minutes is an
/// hour (half the strain, the real-world anchors of 30 to 90 kept), and
/// the card says "7-minute commute", not "105-minute".
#[test]
fn commute_stress_is_judged_in_real_minutes() {
    let mut w = street();
    let home = building(&mut w, Vec2::new(1000.0, 30.0), LandUse::Residential);
    let job = building(&mut w, Vec2::new(0.0, 30.0), LandUse::Commercial);
    let (id, _) = person(&mut w, home, 5);
    w.citizens[id].work = Some(job);
    assert_eq!(w.config.traffic_seconds_per_tick, 4.0, "the clock runs 15 times faster than the motion");
    let key = w.wheels_key(id);
    let h = crate::stress::HomeExposure::default();
    let commute_part = |w: &World| {
        let d = w.stress_day(id, &w.citizens[id], &h, 1);
        let (_, parts) = crate::stress::day_load(&d);
        (d.commute_min, parts.iter().find(|p| p.0 == Cause::Commute).map_or(0.0, |p| p.1))
    };
    w.citizens[id].commute.note_work_trip_between(105, key);
    assert_eq!(commute_part(&w), (7.0, 0.0), "a 7-minute commute is no strain");
    w.citizens[id].commute.work_minutes = 900;
    let (m, part) = commute_part(&w);
    assert_eq!(m, 60.0);
    assert!((part - crate::stress::W_COMMUTE * 0.5).abs() < 1e-5, "an hour each way: half the strain ({part})");
    w.citizens[id].commute.work_minutes = 1500;
    assert!((commute_part(&w).1 - crate::stress::W_COMMUTE).abs() < 1e-5, "100 real minutes: the full strain");
    // The card quotes real minutes.
    w.citizens[id].commute.work_minutes = 105;
    w.citizens[id].stress.level = 0.0;
    w.daily_stress();
    assert_eq!(w.citizens[id].stress.commute_min, 7);
    // A save from before held the card's clock minutes: read as real on
    // load, and loading again leaves it.
    w.citizens[id].stress.commute_min = 105;
    w.as_old_save();
    w.after_load();
    assert_eq!(w.citizens[id].stress.commute_min, 7);
    w.after_load();
    assert_eq!(w.citizens[id].stress.commute_min, 7);
    // Shift lead stays on the clock: they still set off 130 clock minutes ahead.
    assert_eq!(w.citizens[id].shift_lead(), 105 + 10 + 15);
}

/// [r25-realmin] The one conversion: at 4 s a tick a clock minute is a
/// fifteenth of a real one; at real time (60 s a tick) the factor is 1 and
/// every judgement reads the clock as it is (the old numbers' meaning:
/// stress anchors in clock minutes, a dollar worth `300 / income`
/// minutes).
#[test]
fn real_minutes_are_the_clock_at_real_time() {
    let c = WorldConfig::default();
    assert_eq!(c.real_minutes(150.0), 10.0);
    assert_eq!(c.clock_minutes(10.0), 150.0);
    assert_eq!(c.real_minutes_shown(105), 7);
    assert_eq!(c.real_minutes_shown(3), 1, "any trip at least a minute");
    assert_eq!(c.real_minutes_shown(0), 0);
    let real_time = WorldConfig { traffic_seconds_per_tick: 60.0, ..WorldConfig::default() };
    assert_eq!(real_time.real_minutes(150.0), 150.0);
    assert_eq!(real_time.clock_minutes(7.0), 7.0);
    let mut w = street();
    let home = building(&mut w, Vec2::new(1000.0, 30.0), LandUse::Residential);
    let (id, _) = person(&mut w, home, 6);
    w.citizens[id].income = 80.0;
    // 300 / 80 = 3.75 real minutes a dollar, 56.25 clock minutes.
    assert!((w.real_money_weight(id) - 56.25).abs() < 1e-3, "{}", w.real_money_weight(id));
    // The choices weigh it so only with the switch on (off for now).
    let used = if super::cars::REAL_VALUE_OF_TIME { 56.25 } else { 3.75 };
    assert!((w.money_weight(id) - used).abs() < 1e-3, "{}", w.money_weight(id));
    w.config.traffic_seconds_per_tick = 60.0;
    assert!((w.real_money_weight(id) - 3.75).abs() < 1e-4, "at real time, the old weight: {}", w.real_money_weight(id));
    assert!((w.money_weight(id) - 3.75).abs() < 1e-4);
    // And a 90-minute commute at real time is the full old strain.
    let job = building(&mut w, Vec2::new(0.0, 30.0), LandUse::Commercial);
    w.citizens[id].work = Some(job);
    let key = w.wheels_key(id);
    w.citizens[id].commute.note_work_trip_between(90, key);
    let h = crate::stress::HomeExposure::default();
    assert_eq!(w.stress_day(id, &w.citizens[id], &h, 1).commute_min, 90.0);
}

/// [r25-realmin] The weighing formula only (`trips::option_cost` with
/// `real_money_weight`), not a real mode choice: the game ships with
/// `REAL_VALUE_OF_TIME` off and weighs money on the clock, so this checks
/// what the switch would do, on hand-picked options. A bus 30 clock
/// minutes (2 real) slower than the drive but $3.50 cheaper costs less;
/// with the clock weight the car does (the fare weighed like 40 seconds of
/// real time). A bus far slower in real minutes still costs more.
#[test]
fn the_real_money_weight_formula_favours_a_cheaper_bus_when_real_minutes_differ_little() {
    use super::trips::{option_cost, time_weight};
    let mut w = street();
    let home = building(&mut w, Vec2::new(1000.0, 30.0), LandUse::Residential);
    let (id, _) = person(&mut w, home, 7);
    w.citizens[id].income = 80.0;
    let tw = time_weight(0.5);
    let mw = w.real_money_weight(id);
    // The bus: 150 clock minutes door to door, a $2.50 fare, a crowd.
    // The car: 120 clock minutes, $1 of fuel and a $5 space, a nice seat.
    let bus = option_cost(150.0, tw, 2.5, mw, 3.0, 0.0);
    let car = option_cost(120.0, tw, 6.0, mw, -8.0, 0.0);
    assert!(bus < car, "the cheaper bus: bus {bus:.0} car {car:.0}");
    // Read off the clock (the old weighing), the car won.
    let old_mw = 300.0 / 80.0;
    assert!(option_cost(120.0, tw, 6.0, old_mw, -8.0, 0.0) < option_cost(150.0, tw, 2.5, old_mw, 3.0, 0.0), "the old weighing took the car");
    // A bus 600 clock minutes (40 real) slower still loses to the car.
    assert!(option_cost(720.0, tw, 2.5, mw, 3.0, 0.0) > car, "a far slower bus loses");
}
