//! [r24-stress] Runs a saved city some game days headless and prints, at
//! each midnight: population, treasury, adult mood, medical calls and
//! crimes, people leaving town (by reason), job quits, sick days, workers
//! with a measured trip to work, the stress spread and its top causes, and
//! the sim's time per tick.
//! `cargo run --profile fast -p nd_sim --example stress_probe -- <save.ron> [days] [out.ron]`

use nd_minds::RuleBasedMind;
use nd_sim::citizens::LifeStage;
use nd_sim::services::IncidentKind;
use nd_sim::World;
use std::time::Instant;

fn line(w: &World, label: &str, med: u32, crime: u32, ms: f64) {
    let adults: Vec<_> = w.citizens.values().filter(|c| c.stage() != LifeStage::Child).collect();
    let mood = adults.iter().map(|c| c.mood).sum::<f32>() / adults.len().max(1) as f32;
    let workers = w.citizens.values().filter(|c| c.work.is_some()).count();
    let measured = w.citizens.values().filter(|c| c.work.is_some() && c.commute.work_minutes > 0).count();
    let wm: Vec<u32> = w.citizens.values().filter(|c| c.work.is_some() && c.commute.work_minutes > 0).map(|c| c.commute.work_minutes).collect();
    let wm_mean = wm.iter().sum::<u32>() as f32 / wm.len().max(1) as f32;
    let by = &w.economy.emigrated_by;
    println!(
        "{label}: pop {} treasury {:.0} adult mood {:.3} | medical {med} crimes {crime} | left total {} (hunger {} rent {} crime {} homeless {} unhappy {}) | workers {workers} with trip-to-work {measured} (mean {wm_mean:.0} min) | {ms:.2} ms/tick",
        w.citizens.len(),
        w.economy.treasury,
        mood,
        w.economy.emigrated_total,
        by[0],
        by[1],
        by[2],
        by[3],
        w.economy.emigrated_unhappy,
    );
    stress_line(w);
}

fn stress_line(w: &World) {
    let s = &w.stress;
    let adults: Vec<_> = w.citizens.values().filter(|c| c.stage() != LifeStage::Child && c.home.is_some()).collect();
    let mut tenths = [0u32; 10];
    for c in &adults {
        tenths[((c.stress.level * 10.0) as usize).min(9)] += 1;
    }
    let mean = adults.iter().map(|c| c.stress.level).sum::<f32>() / adults.len().max(1) as f32;
    let mut causes: Vec<(u32, &str)> = nd_sim::stress::Cause::ALL.iter().map(|k| (s.top_causes.get(k.index()).copied().unwrap_or(0), k.label())).collect();
    causes.sort_by(|a, b| b.0.cmp(&a.0));
    let top: Vec<String> = causes.iter().filter(|x| x.0 > 0).take(6).map(|(n, l)| format!("{l} {n}")).collect();
    println!(
        "  stress mean {mean:.3} by tenths {tenths:?}; stressed (>= {:.1}) {}; top causes: {}; sick days {} quits {} left over stress {} (yesterday: sick days {} quits {})",
        nd_sim::stress::STRESSED,
        adults.iter().filter(|c| c.stress.level >= nd_sim::stress::STRESSED).count(),
        top.join(", "),
        s.sick_days_total,
        s.quits_total,
        w.liveability.left_by.get(nd_sim::world::LiveFactor::Stress.index()).copied().unwrap_or(0),
        s.sick_days_yesterday,
        s.quits_yesterday,
    );
    // The homes' exposures: how many over each guideline, and the spread.
    let h: Vec<_> = s.homes.values().collect();
    if !h.is_empty() {
        let over = |f: &dyn Fn(&nd_sim::stress::HomeExposure) -> f32, g: f32| h.iter().filter(|e| f(e) > g).count();
        let pct = |f: &dyn Fn(&nd_sim::stress::HomeExposure) -> f32| {
            let mut v: Vec<f32> = h.iter().map(|e| f(e)).collect();
            v.sort_by(f32::total_cmp);
            format!("p50 {:.0} p90 {:.0} max {:.0}", v[v.len() / 2], v[v.len() * 9 / 10], v[v.len() - 1])
        };
        println!(
            "  homes {}: road dB {} (over 53: {}) rail {} (over 54: {}) aircraft {} (over 45: {}) night {} (over 40: {}) sites {} (over 55: {}); dirty air > 0.3: {}; crime > 0.3: {}; green > 0.5: {}",
            h.len(),
            pct(&|e| e.road_db),
            over(&|e| e.road_db, 53.0),
            pct(&|e| e.rail_db),
            over(&|e| e.rail_db, 54.0),
            pct(&|e| e.air_db),
            over(&|e| e.air_db, 45.0),
            pct(&|e| e.night_db),
            over(&|e| e.night_db, 40.0),
            pct(&|e| e.site_db),
            over(&|e| e.site_db, 55.0),
            over(&|e| e.dirty_air, 0.3),
            over(&|e| e.crime, 0.3),
            over(&|e| e.green, 0.5),
        );
    }
    // Trips to work as measured: the spread.
    let mut wm: Vec<u32> = w.citizens.values().filter(|c| c.work.is_some() && c.commute.work_minutes > 0).map(|c| c.commute.work_minutes).collect();
    wm.sort();
    if !wm.is_empty() {
        println!("  trip to work minutes p25 {} p50 {} p75 {} p90 {}; shift lead mean {:.0}", wm[wm.len() / 4], wm[wm.len() / 2], wm[wm.len() * 3 / 4], wm[wm.len() * 9 / 10], w.citizens.values().filter(|c| c.work.is_some()).map(|c| c.commute.shift_lead() as f32).sum::<f32>() / w.citizens.values().filter(|c| c.work.is_some()).count().max(1) as f32);
    }
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let days: u64 = args.get(2).and_then(|s| s.parse().ok()).unwrap_or(2);
    let mut w = World::from_save_bytes(&std::fs::read(&args[1]).unwrap()).expect("load");
    let mut m = RuleBasedMind::default();
    line(&w, &format!("load day {} {:02}:{:02}", w.clock.day(), w.clock.hour(), w.clock.minute_of_day() % 60), 0, 0, 0.0);
    // To the first midnight, then whole days, read just before each midnight.
    let mut med = 0u32;
    let mut crime = 0u32;
    let mut ticks = 0u64;
    let mut t0 = Instant::now();
    let mut done = 0u64;
    while done < days {
        if w.clock.minute_of_day() == 1439 {
            med = w.services.stats.incidents_today[IncidentKind::Medical.index()];
            crime = w.services.stats.incidents_today[IncidentKind::Crime.index()];
        }
        let day0 = w.clock.day();
        w.tick(&mut m);
        w.events.clear();
        ticks += 1;
        if w.clock.day() != day0 {
            let ms = t0.elapsed().as_secs_f64() * 1000.0 / ticks as f64;
            line(&w, &format!("day {}", w.clock.day()), med, crime, ms);
            ticks = 0;
            t0 = Instant::now();
            done += 1;
        }
    }
    // What the midnight stress pass costs: the homes' exposures, measured.
    let t = Instant::now();
    let n = w.measure_home_exposures().len();
    println!("measure_home_exposures: {n} homes in {:.1} ms", t.elapsed().as_secs_f64() * 1000.0);
    // Optionally keep the city as it ended, for a look in the game.
    if let Some(out) = args.get(3) {
        std::fs::write(out, w.to_ron().expect("save")).expect("write");
        println!("saved {out}");
    }
}
