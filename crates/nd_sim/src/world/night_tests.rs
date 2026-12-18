//! [r38-load] Tests of the night's passes (`tick::NIGHT`): spread over the
//! minutes after midnight, the books add up as when one tick did it all, and
//! each day's record holds what was booked in it.

use super::*;
use crate::mind::IdleMind;
use crate::world::tick::NIGHT;

/// The demo district built out and lived in, at 23:59.
fn town() -> World {
    let mut w = World::new(WorldConfig { immigration_interval: 2, ..WorldConfig::default() });
    crate::scenarios::demo_district(&mut w);
    let lots: Vec<LotId> = w.lots.iter().filter(|(_, l)| l.usable() && l.building.is_none()).map(|(id, _)| id).collect();
    for l in lots {
        w.build_on(l);
        if let Some(b) = w.lots[l].building {
            w.finish_construction(b);
        }
    }
    while w.clock.minute_of_day() != 1439 || w.households.len() < 40 {
        w.tick(&mut IdleMind);
        assert!(w.clock.tick < 4 * 1440, "people move in ({})", w.households.len());
    }
    w
}

fn run(w: &mut World, ticks: u64) {
    for _ in 0..ticks {
        w.tick(&mut IdleMind);
    }
}

#[test]
fn the_nights_passes_run_once_each_in_their_minutes() {
    assert!(NIGHT.windows(2).all(|p| p[0].0 < p[1].0), "one a minute, in order");
    let mut w = town();
    assert_eq!(w.night_left, 0, "nothing is left by day");
    w.tick(&mut IdleMind);
    assert_eq!(w.night_left as usize, NIGHT.len(), "midnight leaves them all");
    for m in 1..=NIGHT[NIGHT.len() - 1].0 {
        w.tick(&mut IdleMind);
        assert_eq!(w.clock.minute_of_day(), m);
        assert_eq!(w.night_left as usize, NIGHT.iter().filter(|p| p.0 > m).count(), "at minute {m}");
    }
    // Half way through the night, saved and loaded: the rest still runs, and
    // the wages paid reach the businesses' books.
    let mut w = town();
    run(&mut w, 8);
    assert!(!w.wages_paid.is_empty(), "wages paid, books not yet closed");
    let mut back = World::from_ron(&w.to_ron().unwrap()).unwrap();
    assert_eq!((back.night_left, &back.wages_paid), (w.night_left, &w.wages_paid));
    run(&mut w, 30);
    run(&mut back, 30);
    assert_eq!((back.night_left, back.wages_paid.len()), (0, 0));
    assert_eq!(back.economy.treasury, w.economy.treasury);
}

/// The same night, spread and all in one tick: the same wages, rents and taxes, and money neither
/// made nor lost.
#[test]
fn the_nights_books_add_up_the_same_as_in_one_tick() {
    let mut spread = town();
    let opened = spread.economy.treasury - spread.economy.ledger.today.iter().sum::<f32>();
    let mut at_once = spread.exact_copy();
    spread.tick(&mut IdleMind);
    at_once.tick(&mut IdleMind);
    assert_eq!(at_once.night_left as usize, NIGHT.len());
    at_once.night_left = 0;
    for (_, pass) in NIGHT {
        pass(&mut at_once);
    }
    // The closed day's ledger is the whole of the treasury's change in it.
    let d = spread.economy.history.days.back().unwrap().clone();
    let booked = spread.economy.ledger.today.iter().sum::<f32>();
    let closed: f32 = d.ledger.iter().sum();
    assert!((opened + closed + booked - spread.economy.treasury).abs() < 1.0, "{opened} + {closed} + {booked} = {}", spread.economy.treasury);

    run(&mut spread, 30);
    run(&mut at_once, 30);
    assert_eq!(spread.night_left, 0);
    let close = |a: f32, b: f32, what: &str| assert!((a - b).abs() <= 0.03 * b.abs().max(100.0), "{what}: {a} spread, {b} at once");
    for f in [Flow::IncomeTax, Flow::BusinessTax, Flow::StaffWages] {
        close(spread.economy.ledger.today_of(f), at_once.economy.ledger.today_of(f), f.label());
    }
    close(spread.economy.treasury, at_once.economy.treasury, "treasury");
    let purses = |w: &World| w.households.values().map(|h| h.money).sum::<f32>();
    close(purses(&spread), purses(&at_once), "the households' money");
    assert!(spread.wages_paid.is_empty() && at_once.wages_paid.is_empty(), "every wage is on its business's books");
    assert_eq!((spread.ledger_sum(), at_once.ledger_sum()), (0, 0), "no money made or lost");
}

/// [r38-load] The trade booked over two whole days, tick by tick, is what
/// their records say: nothing booked in the minutes before a night's pass is
/// lost, and none of yesterday's is still called today's after midnight.
#[test]
fn the_days_record_holds_all_the_trade_booked_in_it() {
    let mut w = town();
    let count = |w: &World| {
        let m = &w.economy.market;
        [m.imports_today as f64, m.exports_today as f64, m.deals_today as f64, m.food.today.made as f64]
    };
    // [r40-people] (review) Bare shelves at 23:59, so the hour's market at
    // midnight imports for certain: the trade booked on the day boundary
    // itself is tested, however the day before left the stocks.
    let bare_shelves = |w: &mut World| {
        for b in w.buildings.values_mut() {
            if let Some(bz) = b.business_mut() {
                bz.stock.clear();
                bz.inbound.clear();
            }
        }
    };
    bare_shelves(&mut w);
    w.tick(&mut IdleMind);
    for day in 0..2 {
        let mut last = count(&w);
        let mut booked = last;
        let early = booked;
        for _ in 1..1440 {
            w.tick(&mut IdleMind);
            let now = count(&w);
            for i in 0..4 {
                assert!(now[i] >= last[i], "count {i} went from {} to {} at {}", last[i], now[i], w.clock.format_hhmm());
                booked[i] += now[i] - last[i];
            }
            last = now;
        }
        assert!(early[0] + early[1] > 0.0 && booked[0] > early[0], "trade at midnight and by day: {early:?} of {booked:?}");
        bare_shelves(&mut w);
        w.tick(&mut IdleMind);
        let d = w.economy.history.days.back().expect("a day closed");
        for (said, b, what) in [(d.imports as f64, booked[0], "imports"), (d.exports as f64, booked[1], "exports"), (d.deals as f64, booked[2], "deals"), (w.economy.market.food.yesterday.made as f64, booked[3], "groceries made")] {
            assert!((said - b).abs() <= 1e-3 * b.max(1.0), "day {day}, {what}: the record says {said}, {b} was booked");
        }
    }
}

/// Everyone always wants a stroll.
struct Restless;
impl crate::mind::MindProvider for Restless {
    fn decide(&mut self, _: &crate::mind::MindContext) -> Option<crate::mind::Decision> {
        Some(crate::mind::Decision { intent: crate::mind::Intent::Wander, thought: String::new(), memory: None })
    }
    fn name(&self) -> &'static str {
        "restless"
    }
}

/// [r38-load] The cap on trips a tick puts people off in turn: the next
/// tick starts with the first one put off, not with the lowest ids again.
#[test]
fn those_put_off_by_the_trip_cap_go_first_next_tick() {
    let mut w = town();
    let cap = crate::world::trips::TRIP_STARTS_PER_TICK as usize;
    let model = w.citizens.values().find(|c| c.home.is_some()).expect("someone at home").clone();
    let ids: Vec<CitizenId> = (0..cap * 3).map(|_| w.citizens.insert(model.clone())).collect();
    let send_home = |w: &mut World| {
        let tick = w.clock.tick;
        for c in w.citizens.values_mut() {
            c.activity = Activity::Idle;
            c.next_decision_tick = tick;
        }
    };
    let mut set_off: std::collections::BTreeSet<CitizenId> = Default::default();
    for _ in 0..w.citizens.len() / cap + 1 {
        send_home(&mut w);
        w.step_citizens(&mut Restless);
        let out: Vec<CitizenId> = w.citizens.iter().filter(|(_, c)| c.activity.is_traveling()).map(|(id, _)| id).collect();
        assert!(out.len() <= cap + 1, "{} set off in a tick", out.len());
        set_off.extend(out);
    }
    assert!(w.first_put_off.is_some(), "the cap was reached");
    let new = ids.iter().filter(|id| set_off.contains(id)).count();
    assert!(new * 2 > ids.len(), "everyone gets a turn: {new} of the {} newest set off", ids.len());
}
