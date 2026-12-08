//! [r32-play] The perf budget: the demo district a few days in (the
//! rule-based mind), a day of its ticks, and the work the hot passes did
//! (`nd_sim::work`, feature `work-counts`): riders looked at for the
//! following gap, walk-search steps, places chosen and the buildings looked
//! through for each. Counts of work, not wall time, so the test is not
//! flaky; each budget is about three times what the passes do today
//! (2026-12-07), so only a real blow-up (a scan of everyone inside a
//! per-person step, a search gone wide) fails it. A failure names the pass
//! and its count: `perf_probe measure` (feature `profile`) prints the same
//! counts for a saved city.

mod common;

use common::*;
use nd_minds::RuleBasedMind;

/// (counter, divided by, budget). `None`: per citizen per tick. Measured
/// 2026-12-07 (demo day 5, 2,213 people): rider steps 1.05 a rider out,
/// 13.7 riders looked at a gap look, 91 heap pops a walk search, 338
/// buildings a place chosen, 0.0011 places a citizen-tick, 1.8 in all.
const BUDGETS: &[(&str, Option<&str>, f64)] = &[
    // Each rider rides once a tick (a few twice: put off behind the rider ahead).
    ("rider_steps", Some("riders_out"), 1.5),
    // Riders in the cells round a rider, for its following gap.
    ("rider_gap_entries", Some("rider_gap_looks"), 45.0),
    // Nodes taken off the walk search's heap, per search.
    ("walk_pops", Some("walk_searches"), 300.0),
    // Buildings looked through per place chosen.
    ("place_buildings_scanned", Some("place_choices"), 1000.0),
    // Places chosen per citizen per tick.
    ("place_choices", None, 0.004),
    // Everything counted, per citizen per tick.
    ("all", None, 6.0),
];

#[test]
fn the_hot_passes_stay_within_their_work_budget() {
    let mut w = demo_world();
    let mut minds = RuleBasedMind::default();
    for _ in 0..(4 * 1440) {
        w.tick(&mut minds);
    }
    let _ = nd_sim::work::take();
    let mut people = 0u64;
    for _ in 0..1440 {
        w.tick(&mut minds);
        people += w.citizens.len() as u64;
    }
    let counts = nd_sim::work::take();
    let get = |k: &str| counts.get(k).copied().unwrap_or(0) as f64;
    let all: f64 = counts.values().map(|&v| v as f64).sum();
    println!("demo day 5: {} people, {:?}", w.citizens.len(), counts);
    assert!(w.citizens.len() > 300, "a town to measure: {}", w.citizens.len());
    for k in ["riders_out", "rider_gap_looks", "walk_searches", "place_choices"] {
        assert!(get(k) > 0.0, "{k} ran: {counts:?}");
    }
    let mut over = Vec::new();
    for &(name, per, budget) in BUDGETS {
        let n = if name == "all" { all } else { get(name) };
        let v = match per {
            Some(d) => n / get(d).max(1.0),
            None => n / people.max(1) as f64,
        };
        println!("{name:<24} {v:>10.3} (budget {budget})");
        if v > budget {
            over.push(format!("{name} {v:.3} over its budget {budget} ({n} per {})", per.unwrap_or("citizen-tick")));
        }
    }
    assert!(over.is_empty(), "work over budget: {over:?}");
}
