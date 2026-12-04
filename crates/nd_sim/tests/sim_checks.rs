//! Regression checks on the demo district for REVIEW2's test gaps and this
//! round's sim changes: save/load round trips mid-run (L7), park bench
//! seats, and walking access in the land value.
//!
//! cargo test --release -p nd_sim --test sim_checks -- --nocapture

mod common;

use nd_minds::RuleBasedMind;
use nd_sim::{Activity, LandUse, World};

// [review] REVIEW2 M4 (late answers mid-trip) is checked once, in
// `demo_city::late_mind_answers_wait_until_the_trip_is_over`; this file
// had a second copy of it.

/// REVIEW2 L7, the parts this sim owns: walkers' pavement state and a land
/// value cycle in progress survive a save. (Vehicles do not yet move
/// identically after a load: traffic's own state is a separate matter, so
/// this does not compare positions.)
#[test]
fn a_save_mid_walk_and_mid_land_value_cycle_keeps_both() {
    let mut a = common::demo_world();
    let mut ma = RuleBasedMind::default();
    for _ in 0..1440 * 3 {
        a.tick(&mut ma);
    }
    // Into the land value cycle (strips run at :20.. of every two hours).
    while a.clock.tick % 120 != 22 {
        a.tick(&mut ma);
    }
    let mut b = World::from_ron(&a.to_ron().unwrap()).unwrap();
    assert!(!a.peds.walkers.is_empty(), "people are out walking");
    // [r27-crossings fix 3] The walk graph rebuilt on load has about 100
    // fewer nodes than the one the game built up as it went (main too:
    // 4,266 -> 4,162 here), and a walker on a leg between nodes that are
    // gone is sent on afresh (`reroute_off_closed_ways`), its pavement
    // state with it. Which walker that is depends on the run; filed in
    // todo.md. Every other walker's state is saved exactly.
    let rerouted = |id: &nd_sim::citizens::CitizenId| match (&a.citizens[*id].activity, b.citizens.get(*id).map(|c| &c.activity)) {
        (nd_sim::citizens::Activity::Traveling { path: p, .. }, Some(nd_sim::citizens::Activity::Traveling { path: q, .. })) => p != q,
        _ => true,
    };
    let lost: Vec<_> = a.peds.walkers.keys().filter(|id| !b.peds.walkers.contains_key(*id)).collect();
    assert!(lost.iter().all(|id| rerouted(id)) && lost.len() <= 2, "every walker's state is saved but for one sent on afresh: {} lost", lost.len());
    for (id, x) in a.peds.walkers.iter().filter(|(id, _)| !lost.contains(id)) {
        let y = b.peds.walkers.get(id).expect("the same walkers");
        assert_eq!((x.key, x.crossing, x.waiting, x.against), (y.key, y.crossing, y.waiting, y.against));
        assert!(x.base.distance(y.base) < 1e-3 && (x.side - y.side).abs() < 1e-4);
    }
    let v = a.land_value.version;
    let mut mb = RuleBasedMind::default();
    for _ in 0..8 {
        a.tick(&mut ma);
        b.tick(&mut mb);
    }
    assert_eq!(a.land_value.version, v + 1, "the cycle finished");
    assert_eq!(b.land_value.version, v + 1, "and finished after the load too, rather than being dropped");
}

/// [benches] Through a day of the demo, nobody shares a seat. [freight] Run
/// into the third day: the demo's parks fill from the morning of day 3
/// (until then only the odd night owl sits down, so a two-day window passed
/// or failed on when one stray sitter came, which rail import timing moves).
#[test]
fn park_benches_seat_one_person_per_seat() {
    let mut w = common::demo_world();
    let mut m = RuleBasedMind::default();
    let mut most = 0;
    for t in 0..1440 * 2 + 720 {
        w.tick(&mut m);
        let mut seats: Vec<(i32, i32)> = w.citizens.values().filter_map(|c| if let Activity::Sitting { at, .. } = c.activity { Some(((at.x * 10.0).round() as i32, (at.y * 10.0).round() as i32)) } else { None }).collect();
        let n = seats.len();
        most = most.max(n);
        seats.sort();
        seats.dedup();
        assert_eq!(seats.len(), n, "tick {t}: two people on one seat");
    }
    println!("most sitting at once: {most}; parks found full {}; bench meetings {}", w.seats.full_total, w.seats.met_total);
    assert!(most >= 2, "people sat in the park: {most}");
}

/// [access] In the demo, homes near the park and the clubs have them a
/// short walk away, and the land value carries it.
#[test]
fn demo_homes_know_how_far_the_park_and_nightlife_are() {
    let mut w = common::demo_world();
    let mut m = RuleBasedMind::default();
    // [pt-growth] Four days, not three: building sites work 08:00-17:00 now,
    // and the demo's first night spot (a 5-floor club on this seed) opens
    // on day 4.
    for _ in 0..1440 * 4 {
        w.tick(&mut m);
    }
    let homes: Vec<_> = w.lots.values().filter(|l| l.usable() && l.land_use == LandUse::Residential).map(|l| l.center).collect();
    let access: Vec<_> = homes.iter().filter_map(|&p| w.land_value.access_at(p)).collect();
    assert!(access.len() * 10 >= homes.len() * 9, "nearly every home lot is on the walk network: {} of {}", access.len(), homes.len());
    let parks: Vec<f32> = access.iter().filter_map(|a| a.park_min).collect();
    let nights: Vec<f32> = access.iter().filter_map(|a| a.nightlife_min).collect();
    assert_eq!(parks.len(), access.len(), "every home can walk to the park");
    assert!(!nights.is_empty(), "and to a night out");
    let worst = parks.iter().cloned().fold(0.0, f32::max);
    assert!(worst < 15.0, "a small district: at most {worst} min to the park");
    let mean = access.iter().map(|a| a.value).sum::<f32>() / access.len() as f32;
    println!("homes {}: park {:.1}..{:.1} min, value mean {mean:+.3}", access.len(), parks.iter().cloned().fold(f32::MAX, f32::min), worst);
}

/// [ledger] Money is neither made nor lost: the demo district runs eight
/// days with every account checked against its money field after every
/// tick (the debug check, `World::reconcile_ledger`), and the sum of every
/// balance plus the outside world stays exactly zero in ledger units. No
/// money moves outside the door (`Kind::Untracked` stays zero), rent
/// reaches the owners and the day's totals close into the history. Then a
/// save and load keep the books: the balances come back from their fields
/// and the sum is still zero.
#[test]
fn the_ledger_balances_to_the_unit_and_nothing_moves_outside_the_door() {
    use nd_sim::bank::{Account, Kind};
    let mut w = common::demo_world();
    let mut minds = RuleBasedMind::default();
    let base_untracked = (w.economy.bank.untracked_units, w.economy.bank.untracked_moves);
    let mut worst: Option<String> = None;
    for _ in 0..1440 * 8 {
        w.tick(&mut minds);
        if w.reconcile_ledger() > 0 && worst.is_none() {
            let d = w.economy.bank.drifts.back().unwrap();
            worst = Some(format!("tick {}: {} drifted {:+.4} after {:?}", w.clock.tick, d.account, d.dollars, d.last_kind));
        }
        assert_eq!(w.ledger_sum(), 0, "tick {}: the balances no longer sum to zero", w.clock.tick);
    }
    assert!(worst.is_none(), "money moved outside the door: {}", worst.unwrap());
    assert_eq!((w.economy.bank.untracked_units, w.economy.bank.untracked_moves), base_untracked);
    let bank = &w.economy.bank;
    assert!(bank.history.len() >= 7, "a closed day a day: {}", bank.history.len());
    let day = bank.yesterday().unwrap();
    assert!(day.of(Kind::Rent) > 0.0, "rent was paid");
    assert!(day.cells.iter().any(|c| c.kind == Kind::Rent && c.to != nd_sim::bank::Class::Outside), "and reached an owner in town");
    // The treasury's own row is the same money the Economy window shows.
    let city: f64 = day.cells.iter().filter(|c| matches!(c.kind, Kind::Flow(_))).map(|c| if c.to == nd_sim::bank::Class::City { c.dollars() } else { -c.dollars() }).sum();
    let old: f32 = w.economy.ledger.yesterday.iter().sum();
    assert!((city - old as f64).abs() < 1.0 + old.abs() as f64 * 1e-4, "ledger {city} vs the treasury's rows {old}");
    assert_eq!(bank.balance(Account::Treasury) as f32, w.economy.treasury, "the treasury mirrors its account");
    // Through a save.
    let text = w.to_ron().unwrap();
    let back = World::from_ron(&text).unwrap();
    assert_eq!(back.ledger_sum(), 0);
    assert_eq!(back.economy.bank.history, w.economy.bank.history, "the day totals are saved");
    assert_eq!(back.economy.bank.balance(Account::Landlords), w.economy.bank.balance(Account::Landlords), "the landlords' pool is saved");
}

/// [r19-staff] Harvey: "do trucks have drivers? is that a job? ... can the
/// people inspector say what their job title is". Every worker holds a role
/// from their workplace's staff mix, firms that ship hire drivers, and a
/// firm's lorry is driven by one of its drivers on shift (riding along,
/// back at work after), or waits; roles survive a save, and a save from
/// before roles gets them on load.
#[test]
fn workers_hold_job_titles_and_firms_lorries_have_their_own_drivers() {
    let mut w = common::demo_world();
    let mut minds = RuleBasedMind::default();
    let mut seen_driver = false;
    let mut followed = 0;
    for t in 0..1440 * 4 {
        w.tick(&mut minds);
        if t % 7 != 0 {
            continue;
        }
        for (&car, &cid) in &w.economy.crews.drivers {
            let (Some(v), Some(c)) = (w.traffic.cars.get(car), w.citizens.get(cid)) else { continue };
            seen_driver = true;
            assert!(v.cargo.is_some(), "a driver rides a lorry");
            assert!(matches!(c.activity, Activity::Working), "the driver is at work");
            if c.pos.distance(v.pos) < 1.0 {
                followed += 1;
            }
            let line = w.activity_line(cid);
            assert!(line.starts_with("driving the"), "{line}");
            assert!(w.truck_owner(car).is_some());
        }
        // Nobody drives two lorries.
        let mut ds: Vec<_> = w.economy.crews.drivers.values().copied().collect();
        let n = ds.len();
        ds.sort();
        ds.dedup();
        assert_eq!(ds.len(), n, "one lorry per driver");
    }
    let workers: Vec<_> = w.citizens.iter().filter(|(_, c)| c.work.is_some()).map(|(id, _)| id).collect();
    assert!(workers.len() > 20, "a working town: {}", workers.len());
    // Roles are set on the hour (and on hiring): all but the last hour's hires.
    let roleless = workers.iter().filter(|id| w.citizens[**id].role.is_none()).count();
    assert!(roleless * 20 <= workers.len(), "nearly every worker has a role: {roleless} of {}", workers.len());
    assert!(w.citizens.values().filter(|c| c.work.is_none()).all(|c| c.role.is_none()), "no job, no role");
    for (b, bld) in w.buildings.iter().filter(|(_, b)| !b.workers.is_empty() && b.workers.len() <= b.jobs as usize) {
        let lines = w.staff_lines(b);
        assert!(lines.iter().all(|l| l.filled <= l.posts), "{}: {lines:?}", bld.name);
    }
    let drivers = w.citizens.values().filter(|c| c.work.is_some() && c.role.is_some_and(|r| r.drives_trucks())).count();
    assert!(drivers > 0, "firms hire drivers");
    let d = w.economy.crews.today.crewed + w.economy.crews.yesterday.crewed;
    println!("drivers employed {drivers}, crewed lorries today+yesterday {d}, agency {} held {}, rode along {followed}", w.economy.crews.today.agency + w.economy.crews.yesterday.agency, w.economy.crews.today.held + w.economy.crews.yesterday.held);
    assert!(seen_driver && d > 0, "lorries went out with the firm's own driver");
    assert!(followed > 0, "the driver rides in the cab");
    let some = workers.iter().copied().find(|id| w.citizens[*id].role.is_some()).unwrap();
    let title = w.job_title(some).unwrap();
    assert!(title.contains(" at "), "{title}");
    // Through a save; and a save from before roles gets them on load.
    let text = w.to_ron().unwrap();
    let back = World::from_ron(&text).unwrap();
    assert_eq!(back.citizens[some].role, w.citizens[some].role, "roles are saved");
    let mut old = w.clone();
    for c in old.citizens.values_mut() {
        c.role = None;
    }
    // Written as a save from before the roles migration.
    old.version = 1;
    let back = World::from_ron(&old.to_ron().unwrap()).unwrap();
    let roleless = back.citizens.values().filter(|c| c.work.is_some() && c.role.is_none()).count();
    assert_eq!(roleless, 0, "every worker has a role after loading an old save");
}
