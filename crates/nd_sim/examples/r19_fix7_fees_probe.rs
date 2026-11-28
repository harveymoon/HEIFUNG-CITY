//! [r19-fix7] GR1: a day (or `hours`) on a save: the next town's emergency
//! calls and fees per kind, mutual aid, and what the same calls would have
//! cost at the old billing (every call at the full fee, no cap);
//! population and treasury.
//!
//! cargo run --profile fast -p nd_sim --example r19_fix7_fees_probe -- save.ron [hours]

use nd_sim::services::OUT_OF_TOWN_FEE;
use nd_sim::World;

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let src = args.get(1).cloned().expect("save path");
    let hours: u64 = args.get(2).and_then(|s| s.parse().ok()).unwrap_or(24);
    let mut w = World::read_save(&src).expect("load");
    let mut minds = nd_minds::RuleBasedMind::default();
    let (pop0, cash0) = (w.citizens.len(), w.economy.treasury);
    println!("{src}: day {} {:02}:{:02}, people {pop0}, treasury {cash0:.0}", w.clock.day() + 1, w.clock.hour(), w.clock.minute_of_day() % 60);
    let (mut calls, mut fees, mut old) = ([0u32; 3], [0f64; 3], 0f64);
    let (mut mutual, mut mutual_fees) = (0u32, 0f64);
    let mut flush = |w: &World| {
        let st = &w.services.stats;
        for k in 0..3 {
            calls[k] += st.out_of_town_calls_by_kind[k];
            fees[k] += st.out_of_town_fees_by_kind[k] as f64;
            old += st.out_of_town_calls_by_kind[k] as f64 * OUT_OF_TOWN_FEE[k] as f64;
        }
        mutual += st.mutual_aid_today;
        mutual_fees += st.mutual_aid_fees_today as f64;
    };
    let end = w.clock.tick + hours * 60;
    let t0 = std::time::Instant::now();
    while w.clock.tick < end {
        if w.clock.minute_of_day() == 1439 {
            flush(&w);
        }
        w.tick(&mut minds);
        w.drain_events();
    }
    if w.clock.minute_of_day() != 0 {
        flush(&w);
    }
    let new: f64 = fees.iter().sum();
    let cash1 = w.economy.treasury as f64;
    for (k, kind) in ["fire", "crime", "medical"].into_iter().enumerate() {
        println!("  {}: {} calls by the next town, billed {:.0} (old billing {:.0})", kind, calls[k], fees[k], calls[k] as f64 * OUT_OF_TOWN_FEE[k] as f64);
    }
    println!("  mutual aid: {mutual} calls, billed {mutual_fees:.0}");
    println!("  out-of-town fees: {new:.0} now, {old:.0} at the old billing (saved {:.0})", old - new);
    println!(
        "  people {pop0} -> {}, treasury {cash0:.0} -> {cash1:.0} (at the old billing about {:.0}); {:.0} s",
        w.citizens.len(),
        cash1 - (old - new),
        t0.elapsed().as_secs_f32()
    );
}
