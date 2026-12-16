//! [r38-load] Tests of the night's passes (`tick::NIGHT`): spread over the
//! minutes after midnight, the day's record and the books add up as when the
//! midnight tick did it all.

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

/// The same night, spread and all in the midnight tick: the same record of
/// the day that closed, the same wages, rents and taxes, and money neither
/// made nor lost.
#[test]
fn the_days_record_and_the_books_add_up_the_same() {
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
    let day = |w: &World| format!("{:?}", w.economy.history.days.back().expect("a day closed"));
    assert_eq!(day(&spread), day(&at_once), "the record of the day that closed");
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
