//! [r25-realmin] A saved city run some days headless, for the before/after
//! of "people judge time in real minutes": every midnight the people,
//! homeless, treasury, stress (mean, share stressed, top causes), job quits
//! and their causes, trips begun by mode, bus and metro riders, jams (mean
//! speed of cars on main roads, cars stalled over two minutes, sampled
//! hourly), unhappy households and the tick time; at the end the same in
//! sum, and the trip to work in clock and real minutes.
//! `cargo run --profile fast -p nd_sim --example r25_realmin_probe -- <save.ron> [days]`

use nd_minds::RuleBasedMind;
use nd_sim::citizens::TripMode;
use nd_sim::stress::Cause;
use nd_sim::traffic::LaneKind;
use nd_sim::World;
use std::collections::{BTreeMap, HashMap};
use std::time::Instant;

const MODES: [TripMode; 9] = [TripMode::Walk, TripMode::Bike, TripMode::Bus, TripMode::Subway, TripMode::Train, TripMode::Taxi, TripMode::Car, TripMode::Ferry, TripMode::Cable];

#[derive(Default, Clone)]
struct Day {
    modes: [u64; 16],
    speed: (f64, u64),
    stalled: (u64, u64),
    quits: BTreeMap<String, u32>,
}

fn jams(w: &World, d: &mut Day) {
    let net = &w.traffic.net;
    let mut stalled = 0u64;
    for (_, c) in w.traffic.cars.iter() {
        if c.v < 0.5 && c.stalled > 120.0 {
            stalled += 1;
        }
        let Some(&lane) = c.route.get(c.idx) else { continue };
        let Some(l) = net.lanes.get(lane as usize) else { continue };
        if let LaneKind::Road { segment, .. } = l.kind {
            let s = w.roads.segment(segment);
            if s.lanes() >= 4 || s.is_highway() {
                d.speed.0 += c.v as f64;
                d.speed.1 += 1;
            }
        }
    }
    d.stalled.0 += stalled;
    d.stalled.1 += 1;
}

fn mix(m: &[u64; 16]) -> String {
    let tot: u64 = MODES.iter().map(|x| m[x.index()]).sum();
    let parts: Vec<String> = MODES.iter().map(|x| format!("{} {} ({:.1}%)", x.key(), m[x.index()], m[x.index()] as f64 * 100.0 / tot.max(1) as f64)).collect();
    format!("{tot} trips: {}", parts.join(", "))
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let days: u64 = args.get(2).and_then(|s| s.parse().ok()).unwrap_or(10);
    let mut w = World::from_save_bytes(&std::fs::read(&args[1]).unwrap()).expect("load");
    let mut m = RuleBasedMind::default();
    let real = w.config.traffic_seconds_per_tick / 60.0;
    let left0: u32 = w.liveability.left_by.iter().sum();
    let (quits0, gone0) = (w.stress.quits_total, w.economy.emigrated_total);
    let why0: Vec<u32> = nd_sim::economy::LeaveReason::ALL.iter().map(|r| w.economy.left_for(*r)).collect();
    println!("load day {}; pop {}; homeless {}; treasury {:.0}; stress {:.3} stressed {}", w.clock.day(), w.citizens.len(), w.homeless_people(), w.economy.treasury, w.stress.mean, w.stress.stressed);
    let end = w.clock.day() + days;
    let mut seen: HashMap<nd_sim::CitizenId, u64> = w.citizens.iter().map(|(id, c)| (id, c.commute.started)).collect();
    let (mut ticks, mut worst, mut day_ticks) = (0u64, 0.0f64, 0u64);
    let t0 = Instant::now();
    let mut td = Instant::now();
    let mut day = w.clock.day();
    let mut cur = Day::default();
    let mut all = Day::default();
    let (mut bus_sum, mut metro_sum, mut stressed_sum, mut mean_sum, mut nd) = (0u64, 0u64, 0u64, 0.0f64, 0u64);
    while w.clock.day() < end {
        let t = Instant::now();
        w.tick(&mut m);
        w.events.clear();
        worst = worst.max(t.elapsed().as_secs_f64() * 1000.0);
        ticks += 1;
        day_ticks += 1;
        for (id, c) in w.citizens.iter() {
            let s = c.commute.started;
            let old = seen.insert(id, s);
            if old != Some(s) {
                if let Some(md) = c.commute.mode {
                    cur.modes[md.index()] += 1;
                }
            }
        }
        if w.clock.tick % 60 == 0 {
            jams(&w, &mut cur);
        }
        if std::env::var("FERRY").is_ok() && w.clock.minute_of_day() == 1439 {
            // [r25-realmin fix] The ferries' day, before the counters reset.
            let s = &w.ports.stats;
            println!(
                "  day {} ferries: riders {} fares {:.0} remote sailings {} commuters in {} out {} day trips {} loads {} lorries {} units {} moved off {} island quits {} missed last boat {} car queue peak {} ships out {} waiting cargo {}",
                w.clock.day(),
                s.ferry_riders_today,
                s.ferry_fares_today,
                s.remote_sailings_today,
                s.commuters_in_today,
                s.commuters_out_today,
                s.day_trips_today,
                s.loads_ferried_today,
                s.lorries_ferried_today,
                s.units_ferried_today,
                s.islanders_moved_off_today,
                s.island_jobs_quit_today,
                s.missed_last_boat_today,
                s.car_queue_peak_today,
                s.ships_out,
                s.waiting_cargo,
            );
            let mut by: Vec<(f32, String)> = w
                .economy
                .ledger
                .items_today
                .iter()
                .filter(|e| e.flow == nd_sim::economy::Flow::BusFares)
                .map(|e| {
                    let k = match &e.item {
                        nd_sim::economy::Item::Building(b) => format!("{} ({:?})", w.buildings.get(*b).map_or("?".to_string(), |x| x.name.clone()), b),
                        other => format!("{other:?}"),
                    };
                    (e.amount, format!("{k} x{}", e.count))
                })
                .collect();
            by.sort_by(|a, b| b.0.total_cmp(&a.0));
            let by: Vec<String> = by.iter().take(6).map(|(v, k)| format!("{k} {v:.0}")).collect();
            println!("    fares by item: {}", by.join(", "));
        }
        if w.clock.day() != day {
            day = w.clock.day();
            // Quits of the day: the memory the stress quit writes.
            let since = w.clock.tick.saturating_sub(5);
            for c in w.citizens.values() {
                for mm in c.memories.iter().rev().take(4) {
                    if mm.tick >= since && mm.text.contains("Couldn't take the") {
                        let why = mm.text.split("Couldn't take the ").nth(1).unwrap_or("").trim_end_matches(" any more.").to_string();
                        *cur.quits.entry(why).or_default() += 1;
                    }
                }
            }
            let bus: u32 = w.transit.routes.values().map(|r| r.riders_yesterday).sum();
            let metro = w.subway.stats.riders_yesterday;
            let adults = w.citizens.values().filter(|c| c.stage() != nd_sim::LifeStage::Child).count();
            let causes: Vec<String> = Cause::ALL.iter().filter_map(|c| w.stress.top_causes.get(c.index()).filter(|n| **n > 0).map(|n| (*n, c.key()))).collect::<std::collections::BTreeSet<_>>().into_iter().rev().take(5).map(|(n, k)| format!("{k} {n}")).collect();
            let ms = td.elapsed().as_secs_f64() * 1000.0 / day_ticks.max(1) as f64;
            println!(
                "day {day}: pop {} homeless {} treasury {:.0} | stress {:.3} stressed {} ({:.1}% of adults) top [{}] | quits {} {:?} | unhappy homes {} | bus riders {bus} metro {metro} | main-road speed {:.2} m/s, stalled cars {:.0} | {} | {ms:.1} ms/tick",
                w.citizens.len(),
                w.homeless_people(),
                w.economy.treasury,
                w.stress.mean,
                w.stress.stressed,
                w.stress.stressed as f64 * 100.0 / adults.max(1) as f64,
                causes.join(", "),
                w.stress.quits_yesterday,
                cur.quits,
                w.liveability.unhappy_now,
                cur.speed.0 / cur.speed.1.max(1) as f64,
                cur.stalled.0 as f64 / cur.stalled.1.max(1) as f64,
                mix(&cur.modes),
            );
            // [r25-realmin fix] The island check: hunger, health, work and
            // where the day's treasury change came from.
            let hungry = w.citizens.values().filter(|c| c.satiety < 0.3).count();
            let starving = w.citizens.values().filter(|c| c.hungry_days >= 2).count();
            let left_hunger = w.economy.left_for(nd_sim::economy::LeaveReason::Hunger);
            let workers = w.citizens.values().filter(|c| c.work.is_some()).count();
            let food = w.economy.market.food.yesterday;
            let lg = &w.economy.ledger.yesterday;
            let mut flows: Vec<(f32, &str)> = nd_sim::economy::Flow::ALL.iter().enumerate().map(|(i, f)| (lg[i], f.label())).filter(|x| x.0.abs() >= 500.0).collect();
            flows.sort_by(|a, b| b.0.abs().total_cmp(&a.0.abs()));
            let flows: Vec<String> = flows.iter().take(8).map(|(v, k)| format!("{k} {v:+.0}")).collect();
            println!(
                "  day {day} extra: hungry {hungry} starving {starving} left-for-hunger total {left_hunger} | sick days {} patients {} | workers {workers} waiting immigrants {} | groceries made {:.0} bought {:.0} imported {:.0} bare {} shut {} | ledger net {:+.0}: {}",
                w.stress.sick_days_yesterday,
                w.services.admissions.len(),
                w.economy.waiting_immigrants,
                food.made,
                food.bought,
                food.imported,
                food.empty_shelves,
                food.shut,
                lg.iter().sum::<f32>(),
                flows.join(", "),
            );
            for i in 0..16 {
                all.modes[i] += cur.modes[i];
            }
            all.speed.0 += cur.speed.0;
            all.speed.1 += cur.speed.1;
            all.stalled.0 += cur.stalled.0;
            all.stalled.1 += cur.stalled.1;
            for (k, v) in &cur.quits {
                *all.quits.entry(k.clone()).or_default() += v;
            }
            bus_sum += bus as u64;
            metro_sum += metro as u64;
            stressed_sum += w.stress.stressed as u64;
            mean_sum += w.stress.mean as f64;
            nd += 1;
            cur = Day::default();
            td = Instant::now();
            day_ticks = 0;
        }
    }
    let ms = t0.elapsed().as_secs_f64() * 1000.0 / ticks.max(1) as f64;
    let mut wm: Vec<u32> = w.citizens.values().filter(|c| c.work.is_some() && c.work_trip_minutes() > 0).map(|c| c.work_trip_minutes()).collect();
    wm.sort();
    let pct = |p: usize| if wm.is_empty() { 0 } else { wm[(wm.len() * p / 100).min(wm.len() - 1)] };
    let adults = w.citizens.values().filter(|c| c.stage() != nd_sim::LifeStage::Child).count();
    println!("== after {days} days: pop {} homeless {} treasury {:.0}; {ms:.1} ms a tick (worst {worst:.0})", w.citizens.len(), w.homeless_people(), w.economy.treasury);
    println!("trip to work p50 {} p90 {} clock min = {:.1} / {:.1} real min, over {} workers", pct(50), pct(90), pct(50) as f32 * real, pct(90) as f32 * real, wm.len());
    let causes: Vec<String> = Cause::ALL.iter().filter_map(|c| w.stress.top_causes.get(c.index()).filter(|n| **n > 0).map(|n| (*n, c.key()))).collect::<std::collections::BTreeSet<_>>().into_iter().rev().take(6).map(|(n, k)| format!("{k} {n}")).collect();
    println!("stress at end {:.3}, stressed {} ({:.1}% of adults); mean over days {:.3}, stressed {:.0}; top causes [{}]", w.stress.mean, w.stress.stressed, w.stress.stressed as f64 * 100.0 / adults.max(1) as f64, mean_sum / nd.max(1) as f64, stressed_sum as f64 / nd.max(1) as f64, causes.join(", "));
    println!("quits {} ({:.1} a day) by cause {:?}", w.stress.quits_total - quits0, (w.stress.quits_total - quits0) as f64 / nd.max(1) as f64, all.quits);
    println!("modes (all days) {}", mix(&all.modes));
    println!("bus riders {:.0} a day, metro {:.0} a day; main-road speed {:.2} m/s; stalled cars {:.0} (hourly mean)", bus_sum as f64 / nd.max(1) as f64, metro_sum as f64 / nd.max(1) as f64, all.speed.0 / all.speed.1.max(1) as f64, all.stalled.0 as f64 / all.stalled.1.max(1) as f64);
    let why: Vec<String> = nd_sim::economy::LeaveReason::ALL.iter().zip(&why0).map(|(r, n0)| format!("{} {}", r.key(), w.economy.left_for(*r) - n0)).collect();
    println!("left town {} (by reason: {}; the rest moved on or died); households left unhappy {}; unhappy now {}", w.economy.emigrated_total - gone0, why.join(", "), w.liveability.left_by.iter().sum::<u32>() - left0, w.liveability.unhappy_now);
}
