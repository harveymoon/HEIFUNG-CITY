//! [r18-water] Private boats: they lie at their marina's berths, go out on
//! trips by day on water only, are home before dark, and the same city
//! plays out the same way twice.

use super::*;
use crate::boats::*;
use crate::landscape::{LandscapeParams, LandscapePreset};
use crate::mind::IdleMind;
use crate::ports::PortKind;
use crate::world::boats::{BOAT_INCOME, BOAT_MONEY, KEEP_MONEY_SHARE};

/// A riverside street and a large marina on the bank, joined to it.
fn marina_town() -> (World, BuildingId) {
    let mut w = World::new(WorldConfig { landscape: LandscapeParams::preset(LandscapePreset::RiverValley, 8), ..WorldConfig::default() });
    w.economy.treasury = 500_000.0;
    let r = &w.landscape.rivers[0];
    let p = *r.points.iter().min_by(|a, b| a.y.abs().total_cmp(&b.y.abs())).unwrap();
    let (seg, _, _) = r.nearest(p);
    let flow = r.flow(seg);
    let width = r.width;
    let mut n = Vec2::new(-flow.y, flow.x);
    if n.dot(-p) < 0.0 {
        n = -n;
    }
    let road_at = p + n * (width * 0.5 + 110.0);
    w.add_road(&[road_at - flow * 400.0, road_at + flow * 400.0], 1, 1);
    let marina = w.place_port(PortKind::MarinaLarge, p + n * (width * 0.5 + 20.0)).expect("a marina on the bank");
    let [s0, _] = w.ports.port_of(marina).unwrap().road_line();
    w.add_road(&[s0, road_at - flow * 400.0], 1, 1);
    assert!(w.ports.port_of(marina).unwrap().works());
    (w, marina)
}

/// A boat on every berth, each with its own household, as the marina's
/// owners would have it; the sync held off so the test's owners stay.
fn fill_berths(w: &mut World, marina: BuildingId) -> usize {
    let port = w.ports.port_of(marina).unwrap().clone();
    let (_, berths) = marina_layout(&port, &w.landscape);
    for (i, berth) in berths.iter().enumerate() {
        let owner = w.households.insert(crate::citizens::Household { money: 1e6, ..Default::default() });
        // [r31-people] Its owner, about by the marina's door with the day
        // free: a boat only sails with someone aboard.
        let at = w.building_entrance(marina).unwrap();
        let skipper = w.citizens.insert(crate::citizens::Citizen::newcomer(format!("Skipper {i}"), 500 + i as u64, 45, None, Some(owner), at, 0));
        w.citizens[skipper].activity = Activity::Idle;
        w.citizens[skipper].next_decision_tick = u64::MAX / 2;
        w.households[owner].members.push(skipper);
        let seed = crate::hash::mix2(91, i as u64);
        let kind = if berth.yacht { BoatKind::Yacht } else { BoatKind::ALL[i % 5] };
        w.boats.boats.insert(Boat { kind, name: boat_name(seed, kind), owner, dock: marina, slot: i as u16, berth: berth.pos, berth_yaw: berth.yaw, seed, ..Default::default() });
    }
    w.boats.synced_day = Some(u64::MAX);
    w.boats.key = w.boats_key();
    berths.len()
}

/// A Saturday on the water: boats out from mid-morning, on water all the
/// way, faster than walking, and every one home before dark.
fn saturday(w: &mut World) -> (u32, usize, Vec<(BoatId, u64)>) {
    w.clock = crate::clock::SimClock::starting_at(5, 6, 0);
    w.weather.spell = crate::weather::Spell::Normal;
    w.weather.cloud = 0.2;
    w.weather.temp_c = 24.0;
    let mut minds = IdleMind;
    let mut most = 0;
    let mut homes = Vec::new();
    let mut was_out: BTreeMap<BoatId, bool> = BTreeMap::new();
    while w.clock.hour() < 20 {
        w.weather.cloud = 0.2;
        w.weather.temp_c = 24.0;
        w.weather.wind = 0.2;
        w.tick(&mut minds);
        most = most.max(w.boats.out());
        for (id, b) in w.boats.boats.iter() {
            if let Some(t) = &b.trip {
                for p in &t.path {
                    assert!(w.landscape.is_water(*p), "{} keeps to the water: {p:?}", b.name);
                }
                assert!(w.clock.minute_of_day() as u32 <= HOME_BY, "{} still out at {}", b.name, w.clock.format_hhmm());
            } else if was_out.get(&id).copied().unwrap_or(false) {
                homes.push((id, w.clock.tick));
            }
            was_out.insert(id, b.trip.is_some());
        }
    }
    (w.boats.trips_today, most, homes)
}

#[test]
fn boats_go_out_on_a_fine_saturday_and_are_home_before_dark() {
    let (mut w, marina) = marina_town();
    let n = fill_berths(&mut w, marina);
    assert!(n >= 6, "a large marina has berths: {n}");
    let (trips, most, homes) = saturday(&mut w);
    // [r31-people] Each boat needs its owner free and awake now (one
    // skipper a household here, tiring through the day): fewer than the
    // 4+ the boats made sailing by themselves.
    assert!(trips >= 3, "a fine Saturday: {trips} trips from {n} boats");
    assert!(most >= 1, "out on the water: {most}");
    assert!(!homes.is_empty(), "and back");
    assert_eq!(w.boats.out(), 0, "all home by dark");
    for b in w.boats.boats.values() {
        assert!(b.trips <= 3, "{} went out {} times", b.name, b.trips);
    }
}

/// [r31-people] (PT31-28) Harvey's 'Water Colour' cruised with nobody
/// aboard while its owner was cycling to the zoo. A boat now goes out only
/// with its owner aboard: they walk to the marina, board, are "out on" it
/// until it is back, then come ashore; the card lists them.
#[test]
fn a_boat_goes_out_only_with_its_owner_aboard() {
    let (mut w, marina) = marina_town();
    fill_berths(&mut w, marina);
    w.clock = crate::clock::SimClock::starting_at(5, 6, 0);
    let mut minds = IdleMind;
    let mut seen_aboard = 0;
    while w.clock.hour() < 20 {
        w.weather.cloud = 0.2;
        w.weather.temp_c = 24.0;
        w.weather.wind = 0.2;
        w.tick(&mut minds);
        for b in w.boats.boats.values().filter(|b| b.trip.is_some()) {
            assert!(!b.aboard.is_empty(), "{} out with nobody aboard", b.name);
            let who = b.aboard[0];
            assert_eq!(w.citizens[who].household, Some(b.owner), "its owner's household at the helm");
            assert!(w.activity_line(who).starts_with("out on the"), "{}", w.activity_line(who));
            seen_aboard += 1;
        }
    }
    assert!(seen_aboard > 0, "boats went out");
    assert!(w.boats.boats.values().all(|b| b.aboard.is_empty()), "everyone ashore when the boats are in");
    let skipper = w.citizens.iter().find(|(_, c)| c.memories.iter().any(|m| m.text.starts_with("Took the"))).map(|(id, _)| id).expect("someone took their boat out");
    assert!(!w.on_a_boat(skipper));
    assert!(!w.boats_of(skipper).is_empty(), "their boat is in their holdings");
}

/// [r31-people] Who can keep what: a cashier's purse keeps no boat; a
/// comfortable household a small one; a yacht only the truly wealthy.
#[test]
fn boats_fit_their_owners_means() {
    let (mut w, _) = marina_town();
    let mut hh = |money: f32, income: f32| {
        let h = w.households.insert(crate::citizens::Household { money, ..Default::default() });
        let c = w.citizens.insert(crate::citizens::Citizen::newcomer("Ash Tanaka".into(), 7, 22, None, Some(h), Vec2::ZERO, 0));
        w.citizens[c].income = income;
        w.households[h].members.push(c);
        h
    };
    let (cashier, comfortable, wealthy) = (hh(403.0, 160.0), hh(5_000.0, 180.0), hh(60_000.0, 400.0));
    assert_eq!(w.boat_means(cashier), 0, "no boat on $403");
    assert_eq!(w.boat_means(comfortable), 1);
    assert_eq!(w.boat_means(wealthy), 2);
}

#[test]
fn no_one_goes_out_in_a_storm() {
    let (mut w, marina) = marina_town();
    fill_berths(&mut w, marina);
    w.clock = crate::clock::SimClock::starting_at(5, 9, 0);
    w.weather.spell = crate::weather::Spell::Storm;
    assert_eq!(w.boat_outing_chance(), 0.0);
    w.weather.spell = crate::weather::Spell::Normal;
    w.weather.cloud = 0.2;
    w.weather.temp_c = 24.0;
    w.weather.wind = 0.2;
    let fine = w.boat_outing_chance();
    assert!(fine > 0.0);
    w.clock = crate::clock::SimClock::starting_at(2, 9, 0);
    assert!(w.boat_outing_chance() < fine, "fewer on a weekday");
    w.clock = crate::clock::SimClock::starting_at(5, 19, 0);
    assert_eq!(w.boat_outing_chance(), 0.0, "none set out in the evening");
}

#[test]
fn the_same_day_plays_out_the_same_way_twice() {
    let run = || {
        let (mut w, marina) = marina_town();
        fill_berths(&mut w, marina);
        let (trips, most, homes) = saturday(&mut w);
        let names: Vec<String> = w.boats.boats.values().map(|b| format!("{} {} {}", b.name, b.trips, b.last_home)).collect();
        (trips, most, homes.len(), names)
    };
    assert_eq!(run(), run());
}

#[test]
fn a_berth_no_longer_let_loses_its_boat() {
    let (mut w, marina) = marina_town();
    fill_berths(&mut w, marina);
    assert!(!w.boats.boats.is_empty());
    // No rich households here: the marina lets no berths at all.
    w.sync_private_boats();
    assert!(w.boats.boats.is_empty(), "no owners, no boats");
}

#[test]
fn a_boat_on_fire_at_its_berth_does_not_set_out() {
    // [RS4] Only the boat that is not burning goes out on a trip.
    let (mut w, marina) = marina_town();
    fill_berths(&mut w, marina);
    let ids: Vec<BoatId> = w.boats.boats.keys().collect();
    let (fire, other) = (ids[0], ids[1]);
    for id in ids.iter().skip(2) {
        w.boats.boats.remove(*id);
    }
    w.boats.key = w.boats_key();
    w.clock = crate::clock::SimClock::starting_at(5, 10, 0);
    w.weather.spell = crate::weather::Spell::Normal;
    w.weather.cloud = 0.2;
    w.weather.temp_c = 24.0;
    w.weather.wind = 0.2;
    w.start_boat_fire(fire).expect("a fire aboard");
    for _ in 0..3000 {
        w.clock.tick += 1;
        w.boats_set_out();
        if w.boats.boats[other].trip.is_some() && w.clock.minute_of_day() > 13 * 60 {
            break;
        }
    }
    assert!(w.boats.boats[other].trip.is_some(), "the other boat went out");
    assert!(w.boats.boats[fire].trip.is_none(), "the burning boat stays at its berth");
}

/// [r25-flagsb] (PT30-14, Harvey: "overlapping boats, never let any boats
/// overlap ever") A full marina with five more boats tied up on top of one
/// berth (as works barges were at one quay), a Saturday of trips out and
/// home (to midnight: the day's sync then lets the berths to the town's own
/// households, and this fixture has none): from the first tick on no two
/// hulls touch, lying still or under way, looked at four times a tick; the
/// boats still go out; and each one lies back on its own line once the
/// water round it is clear.
#[test]
fn no_two_hulls_ever_touch() {
    let (mut w, marina) = marina_town();
    let berths = fill_berths(&mut w, marina);
    let port = w.ports.port_of(marina).unwrap().clone();
    let (_, lay) = marina_layout(&port, &w.landscape);
    for i in 0..5 {
        let owner = w.households.insert(crate::citizens::Household { money: 1e6, ..Default::default() });
        let kind = [BoatKind::WorksBarge, BoatKind::Runabout, BoatKind::Sailboat, BoatKind::FishingBoat, BoatKind::JetSki][i];
        w.boats.boats.insert(Boat { kind, name: format!("Piled {i}"), owner, dock: marina, slot: (berths + i) as u16, berth: lay[0].pos, berth_yaw: lay[0].yaw, seed: 700 + i as u64, ..Default::default() });
    }
    w.boats.key = w.boats_key();
    assert!(!w.hull_overlaps(1).is_empty(), "the fixture starts with hulls on top of each other");
    w.clock = crate::clock::SimClock::starting_at(5, 5, 0);
    w.weather.spell = crate::weather::Spell::Normal;
    w.weather.cloud = 0.2;
    w.weather.temp_c = 24.0;
    let mut minds = IdleMind;
    let (mut trips, mut pushed) = (0u32, 0usize);
    for t in 0..19 * 60 - 1 {
        w.tick(&mut minds);
        trips = trips.max(w.boats.boats.values().map(|b| b.trips).sum::<u32>());
        pushed = pushed.max(w.boats.boats.values().filter(|b| b.clear[1] != Vec2::ZERO).count());
        // (The pile it starts with is cleared within the first tick: the
        // first look is at its end.)
        let touching = if t == 0 { w.hull_overlaps(1) } else { w.hull_overlaps(4) };
        if let Some((a, b)) = touching.first() {
            panic!("tick {t}: a {} at {} and a {} at {} overlap ({} pairs)", a.what, a.at, b.what, b.at, touching.len());
        }
    }
    assert!(trips >= 3, "boats still go out on their trips: {trips}");
    assert!(pushed >= 4, "the piled boats lie off the berth they were piled on: {pushed}");
    // Every boat drawn on water it has a right to (no hull pushed up the bank).
    for b in w.boats.boats.values() {
        let p = b.drawn(1.0).0;
        assert!(w.landscape.is_water(p) || !w.landscape.is_water(b.pose(1.0).0), "the {} {} lies on land at {p}", b.kind.label(), b.name);
    }
}

/// [r33-fixes] (r31 review (m)) Boat ownership has hysteresis: a household
/// buys a boat at `BOAT_MONEY` but keeps the one it has down to
/// `KEEP_MONEY_SHARE` of that, so a purse swinging round the line does not
/// sell and buy back a boat from day to day.
#[test]
fn a_boat_is_kept_through_a_lean_spell() {
    let (mut w, marina) = marina_town();
    let h = w.households.insert(crate::citizens::Household { money: BOAT_MONEY + 100.0, ..Default::default() });
    let c = w.citizens.insert(crate::citizens::Citizen::newcomer("Ash Tanaka".into(), 7, 40, None, Some(h), Vec2::ZERO, 0));
    w.citizens[c].income = BOAT_INCOME + 10.0;
    w.households[h].members.push(c);
    assert_eq!(w.boat_means(h), 1, "can buy one");
    w.households[h].money = BOAT_MONEY * 0.8;
    assert_eq!(w.boat_means(h), 0, "too little to buy one");
    let seed = 99;
    w.boats.boats.insert(Boat { kind: BoatKind::JetSki, name: boat_name(seed, BoatKind::JetSki), owner: h, dock: marina, slot: 0, seed, ..Default::default() });
    assert_eq!(w.boat_means(h), 1, "but the one they have is kept");
    w.households[h].money = BOAT_MONEY * KEEP_MONEY_SHARE * 0.9;
    assert_eq!(w.boat_means(h), 0, "sold once the purse is well under the line");
}

/// [r33-fixes] (r31 review (n)) The owner-boards path: an owner away from
/// the marina walks there (`boarding`), boards when they reach the door
/// and sails; the day's count of owners sent is kept past midnight as
/// yesterday's.
#[test]
fn an_owner_away_walks_to_the_marina_and_boards() {
    let (mut w, marina) = marina_town();
    let n = fill_berths(&mut w, marina);
    assert!(n > 0);
    // Every skipper 150-400 m off along the street, not at the door.
    let door = w.building_entrance(marina).unwrap();
    let away = w.roads.nodes.iter().map(|x| x.pos).filter(|p| (150.0..400.0).contains(&p.distance(door))).min_by(|a, b| a.distance(door).total_cmp(&b.distance(door))).expect("a street corner away from the marina");
    let skippers: Vec<CitizenId> = w.citizens.keys().collect();
    for c in &skippers {
        w.citizens[*c].pos = away;
        w.citizens[*c].prev_pos = away;
    }
    w.clock = crate::clock::SimClock::starting_at(5, 6, 0);
    let mut minds = IdleMind;
    let (mut sent, mut sailed_from_away) = (0, 0);
    while w.clock.day() == 5 {
        w.weather.cloud = 0.2;
        w.weather.temp_c = 24.0;
        w.weather.wind = 0.2;
        let boarding: Vec<CitizenId> = w.boats.boats.values().filter_map(|b| b.boarding.map(|x| x.0)).collect();
        w.tick(&mut minds);
        for c in boarding {
            if w.on_a_boat(c) {
                sailed_from_away += 1;
            }
        }
        sent = sent.max(w.boats.boarding_today);
    }
    assert!(sent > 0, "owners were sent to the marina");
    assert!(sailed_from_away > 0, "one walked there, boarded and sailed");
    assert_eq!(w.boats.boarding_today, 0, "a new day");
    assert_eq!(w.boats.boarding_yesterday, sent, "yesterday's count kept past midnight");
}
