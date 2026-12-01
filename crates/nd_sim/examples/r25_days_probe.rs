//! [r25-commute] A saved city run some days headless: every midnight the
//! people, the treasury, the mean stress, the households unhappy at home;
//! at the end the trip-to-work minutes, the stressed by top cause, who left
//! unhappy and why, and the tick time.
//! `cargo run --profile fast -p nd_sim --example r25_days_probe -- <save.ron> [days]`

use nd_minds::RuleBasedMind;
use nd_sim::world::LiveFactor;
use nd_sim::stress::Cause;
use nd_sim::World;
use std::time::Instant;

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let days: u64 = args.get(2).and_then(|s| s.parse().ok()).unwrap_or(10);
    let mut w = World::from_save_bytes(&std::fs::read(&args[1]).unwrap()).expect("load");
    let mut m = RuleBasedMind::default();
    let left0: u32 = w.liveability.left_by.iter().sum();
    let (quits0, sick0, gone0) = (w.stress.quits_total, w.stress.sick_days_total, w.economy.emigrated_total);
    println!("load day {}; pop {}; treasury {:.0}; left unhappy so far {left0}", w.clock.day(), w.citizens.len(), w.economy.treasury);
    let end = w.clock.day() + days;
    let (mut ticks, mut worst) = (0u64, 0.0f64);
    let t0 = Instant::now();
    let mut day = w.clock.day();
    while w.clock.day() < end {
        let t = Instant::now();
        w.tick(&mut m);
        w.events.clear();
        worst = worst.max(t.elapsed().as_secs_f64() * 1000.0);
        ticks += 1;
        if w.clock.day() != day {
            day = w.clock.day();
            let commute = w.liveability.parts.get(LiveFactor::Commute.index()).copied().unwrap_or(0.0);
            println!("day {day}: pop {} treasury {:.0} stress {:.3} stressed {} unhappy homes {} left unhappy {} appeal {:.3} commute part {commute:.3}", w.citizens.len(), w.economy.treasury, w.stress.mean, w.stress.stressed, w.liveability.unhappy_now, w.liveability.left_by.iter().sum::<u32>() - left0, w.liveability.appeal);
        }
    }
    let ms = t0.elapsed().as_secs_f64() * 1000.0 / ticks.max(1) as f64;
    let mut wm: Vec<u32> = w.citizens.values().filter(|c| c.work.is_some() && c.work_trip_minutes() > 0).map(|c| c.work_trip_minutes()).collect();
    wm.sort();
    let pct = |p: usize| if wm.is_empty() { 0 } else { wm[(wm.len() * p / 100).min(wm.len() - 1)] };
    println!("after {days} days: pop {} treasury {:.0}; {ms:.1} ms a tick (worst {worst:.0}); trip to work p50 {} p90 {} max {} over {} workers (over 30 min: {}, over 90: {}, over 150: {})", w.citizens.len(), w.economy.treasury, pct(50), pct(90), wm.last().copied().unwrap_or(0), wm.len(), wm.iter().filter(|x| **x > 30).count(), wm.iter().filter(|x| **x > 90).count(), wm.iter().filter(|x| **x > 150).count());
    let workers = w.citizens.values().filter(|c| c.work.is_some()).count();
    let stale = w.citizens.values().filter(|c| c.work.is_some() && c.commute.work_minutes > 0 && c.work_trip_minutes() == 0).count();
    let never = w.citizens.values().filter(|c| c.work.is_some() && c.commute.work_minutes == 0).count();
    println!("of {workers} workers: {stale} hold minutes of another home or job (not read), {never} have never been timed");
    let causes: Vec<String> = Cause::ALL.iter().filter_map(|c| w.stress.top_causes.get(c.index()).filter(|n| **n > 0).map(|n| (*n, c.key()))).collect::<std::collections::BTreeSet<_>>().into_iter().rev().take(6).map(|(n, k)| format!("{k} {n}")).collect();
    println!("stress mean {:.3}, stressed {}; top causes: {}; quits {} sick days {}", w.stress.mean, w.stress.stressed, causes.join(", "), w.stress.quits_total - quits0, w.stress.sick_days_total - sick0);
    let left: Vec<String> = LiveFactor::ALL.iter().filter_map(|f| w.liveability.left_by.get(f.index()).filter(|n| **n > 0).map(|n| format!("{} {n}", f.key()))).collect();
    println!("left town {} (all reasons); households left unhappy {} in the run (all time by worst part: {}); moved to a better place {}; unhappy now {}", w.economy.emigrated_total - gone0, w.liveability.left_by.iter().sum::<u32>() - left0, left.join(", "), w.liveability.moved_better, w.liveability.unhappy_now);
}
