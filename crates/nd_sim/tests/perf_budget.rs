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

/// (counter, divided by, budget on the demo, budget on a big city). `None`:
/// per citizen per tick. Measured 2026-12-07 (demo day 5, 2,213 people):
/// rider steps 1.05 a rider out, 13.7 riders looked at a gap look, 91 heap
/// pops a walk search, 0.0011 places a citizen-tick, 1.8 in all (1.4 with
/// places scored, 7.3 a choice). [r33-play]
/// Places scored per place chosen (not the city's buildings: that counted
/// its size, not the work) and the big city's column, from DC2 (day 68,
/// 27,143 people, 2026-12-08): rider steps 1.26, 102 riders a gap look (its
/// evening stacks at junctions), 619 pops a walk search, 83 places scored
/// a choice, 0.0007 choices a citizen-tick, 19 in all; each about three
/// times that.
const BUDGETS: &[(&str, Option<&str>, f64, f64)] = &[
    // Each rider rides once a tick (a few twice: put off behind the rider ahead).
    ("rider_steps", Some("riders_out"), 1.5, 2.0),
    // Riders in the cells round a rider, for its following gap.
    ("rider_gap_entries", Some("rider_gap_looks"), 45.0, 300.0),
    // Nodes taken off the walk search's heap, per search.
    ("walk_pops", Some("walk_searches"), 300.0, 1800.0),
    // Places scored (open, of the use, not sworn off) per place chosen.
    ("place_scored", Some("place_choices"), 25.0, 250.0),
    // Places chosen per citizen per tick.
    ("place_choices", None, 0.004, 0.004),
    // Everything counted, per citizen per tick.
    ("all", None, 6.0, 60.0),
];

/// The work counts over `ticks` more ticks of `w`, held to the budgets
/// (column `big`: the big city's); the failures, if any.
fn check(w: &mut nd_sim::World, minds: &mut dyn nd_sim::MindProvider, ticks: usize, big: bool) -> Vec<String> {
    nd_sim::work::enable(true);
    let _ = nd_sim::work::take();
    let mut people = 0u64;
    for _ in 0..ticks {
        w.tick(minds);
        people += w.citizens.len() as u64;
    }
    let counts = nd_sim::work::take();
    let get = |k: &str| counts.get(k).copied().unwrap_or(0) as f64;
    let all: f64 = counts.values().map(|&v| v as f64).sum();
    println!("{} people after {ticks} ticks: {:?}", w.citizens.len(), counts);
    for k in ["riders_out", "rider_gap_looks", "walk_searches", "place_choices"] {
        assert!(get(k) > 0.0, "{k} ran: {counts:?}");
    }
    let mut over = Vec::new();
    for &(name, per, demo, city) in BUDGETS {
        let budget = if big { city } else { demo };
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
    over
}

#[test]
fn the_hot_passes_stay_within_their_work_budget() {
    let mut w = demo_world();
    let mut minds = RuleBasedMind::default();
    for _ in 0..(4 * 1440) {
        w.tick(&mut minds);
    }
    assert!(w.citizens.len() > 300, "a town to measure: {}", w.citizens.len());
    let over = check(&mut w, &mut minds, 1440, false);
    assert!(over.is_empty(), "work over budget: {over:?}");
}

/// [r33-play] The big city's budgets on a saved city (a copy of DC2: the
/// saves are not in the repository): `ND_PERF_SAVE=<save.ron> cargo test
/// --profile fast -p nd_sim --test perf_budget -- --ignored --nocapture`.
/// A few game hours from the save (`ND_PERF_TICKS`, 240).
#[test]
#[ignore]
fn a_big_city_stays_within_its_work_budget() {
    let Some(path) = std::env::var_os("ND_PERF_SAVE") else {
        println!("ND_PERF_SAVE not set: nothing to measure");
        return;
    };
    let ticks: usize = std::env::var("ND_PERF_TICKS").ok().and_then(|v| v.parse().ok()).unwrap_or(240);
    let mut w = nd_sim::World::read_save(std::path::Path::new(&path)).expect("load");
    let mut minds = RuleBasedMind::default();
    let over = check(&mut w, &mut minds, ticks, true);
    assert!(over.is_empty(), "work over budget: {over:?}");
}
