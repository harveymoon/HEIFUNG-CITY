//! [r19-shift] Probe for shift attendance on a save: each hour (at :30),
//! of the employed whose shift covers that hour (`Building::shift_of`, the
//! workplace not shut), the share at their workplace (inside it, working,
//! or at the wheel of the firm's lorry), by kind of workplace, and the top
//! reasons the rest are elsewhere (their activity and trip purpose, with
//! tired / hungry marks). At the end of each day: population, treasury,
//! deals, lorries waiting for a driver, own / covered / agency drivers, the
//! peak of cars on the road and of vehicles standing over ten minutes. Not
//! part of the game.
//!
//! `shift_probe <save.ron> [days=1]` (`SHIFT_KINDS=1` prints every kind each hour)
use nd_minds::{HybridMind, MockBackend};
use nd_sim::citizens::{Activity, EXHAUSTED, TIRED};
use nd_sim::World;
use std::collections::{BTreeMap, BTreeSet};

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let path = args.get(1).expect("save path");
    let days: u64 = args.get(2).and_then(|s| s.parse().ok()).unwrap_or(1);
    let text = std::fs::read(path).expect("read save");
    let mut w = World::from_save_bytes(&text).expect("load");
    let mut minds = HybridMind::new(Box::new(MockBackend::default()));
    // [lunch] `ND_LUNCH=0`: no breakfast before leaving, no lunch breaks.
    w.economy.market.lunch_off = std::env::var("ND_LUNCH").is_ok_and(|v| v == "0");
    // [r19-feat2] `ND_LUNCH_WALK=0`: lunch bought in place (nobody walks out).
    w.economy.market.lunch_walk_off = std::env::var("ND_LUNCH_WALK").is_ok_and(|v| v == "0");
    println!("loaded: day {} {} pop {} treasury {:.0}", w.clock.day(), w.clock.format_hhmm(), w.citizens.len(), w.economy.treasury);
    let all_kinds = std::env::var("SHIFT_KINDS").is_ok();
    let t0 = std::time::Instant::now();
    for _ in 0..days {
        let mut standing_peak = 0usize;
        let mut waiting_peak = 0usize;
        let mut road_peak = 0usize;
        // This hour's peaks: vehicles standing > 10 min, cars on the road.
        let (mut hour_stand, mut hour_road) = (0usize, 0usize);
        let mut day_due = 0usize;
        let mut day_in = 0usize;
        let mut day_kinds: BTreeMap<String, (usize, usize)> = BTreeMap::new();
        let mut day_why: BTreeMap<String, usize> = BTreeMap::new();
        let (mut hungry_sum, mut exhausted_sum, mut samples) = (0usize, 0usize, 0usize);
        // The famished by situation: [employed, at work, at home, pantry empty, child/retiree, no home].
        let mut fam = [0usize; 6];
        let mut since: BTreeMap<nd_sim::CitizenId, u64> = BTreeMap::new();
        let mut commutes: Vec<u64> = Vec::new();
        loop {
            w.tick(&mut minds);
            // Commutes: from the tick a work trip is first seen to arrival.
            if w.clock.tick % 5 == 0 {
                let tick = w.clock.tick;
                for (id, c) in w.citizens.iter() {
                    let to_work = match &c.activity {
                        Activity::Traveling { purpose, .. } | Activity::Driving { purpose, .. } | Activity::Passenger { purpose, .. } => *purpose == nd_sim::Purpose::Work,
                        Activity::Waiting { .. } | Activity::Riding { .. } | Activity::OnTrain { .. } | Activity::OnMetro { .. } => since.contains_key(&id),
                        _ => false,
                    };
                    if to_work {
                        since.entry(id).or_insert(tick);
                    } else if let Some(t) = since.remove(&id) {
                        if matches!(c.activity, Activity::Working) {
                            commutes.push(tick - t);
                        }
                    }
                }
            }
            if w.clock.tick % 10 == 0 {
                let standing = w.traffic.cars.values().filter(|c| c.stalled > 600.0 && !c.bay).count();
                standing_peak = standing_peak.max(standing);
                let road = w.traffic.cars.values().filter(|c| !c.bay).count();
                road_peak = road_peak.max(road);
                hour_stand = hour_stand.max(standing);
                hour_road = hour_road.max(road);
                waiting_peak = waiting_peak.max(w.loads_waiting_for_driver(None));
            }
            if w.clock.minute_of_day() % 60 == 30 {
                let (due, inn, kinds, why) = attendance(&w);
                samples += 1;
                hungry_sum += w.citizens.values().filter(|c| c.satiety < 0.25).count();
                for c in w.citizens.values().filter(|c| c.satiety < 0.25) {
                    fam[0] += c.work.is_some() as usize;
                    fam[1] += (c.work.is_some() && c.inside == c.work) as usize;
                    fam[2] += (c.home.is_some() && c.inside == c.home) as usize;
                    fam[3] += (c.groceries < 1.0) as usize;
                    fam[4] += (c.stage() != nd_sim::LifeStage::Adult) as usize;
                    fam[5] += c.home.is_none() as usize;
                }
                exhausted_sum += w.citizens.values().filter(|c| matches!(c.activity, Activity::Working) && c.wakefulness < EXHAUSTED).count();
                day_due += due;
                day_in += inn;
                for (k, (a, b)) in &kinds {
                    let e = day_kinds.entry(k.clone()).or_default();
                    e.0 += a;
                    e.1 += b;
                }
                for (k, n) in &why {
                    *day_why.entry(k.clone()).or_default() += n;
                }
                let mut why: Vec<_> = why.into_iter().collect();
                why.sort_by_key(|x| std::cmp::Reverse(x.1));
                let top: Vec<String> = why.iter().take(6).map(|(k, n)| format!("{k} {n}")).collect();
                println!(
                    "{:02}:30 on shift {due:5} at work {inn:5} ({:4.1}%) | waiting {} road {} (hour peak {hour_road}) stuck>10min hour peak {hour_stand} | away: {}",
                    w.clock.hour(),
                    pct(inn, due),
                    w.loads_waiting_for_driver(None),
                    w.traffic.cars.values().filter(|c| !c.bay).count(),
                    top.join(", ")
                );
                hour_stand = 0;
                hour_road = 0;
                if all_kinds {
                    let line: Vec<String> = kinds.iter().map(|(k, (a, b))| format!("{k} {b}/{a}")).collect();
                    println!("        {}", line.join("  "));
                }
            }
            if w.clock.minute_of_day() == 1439 {
                break;
            }
        }
        let e = &w.economy;
        let c = &w.economy.crews;
        println!(
            "day {} pop {} treasury {:.0} deals {} | attendance {:.1}% | lorries waiting for a driver now {} (peak {waiting_peak}) | crewed {} (covered {}) agency {} held {} | road peak {road_peak} standing>10min {} (peak {standing_peak}) [{:.0}s]",
            w.clock.day(),
            w.citizens.len(),
            e.treasury,
            e.market.deals_today,
            pct(day_in, day_due),
            w.loads_waiting_for_driver(None),
            c.today.crewed,
            c.today.covered,
            c.today.agency,
            c.today.held,
            w.traffic.cars.values().filter(|c| c.stalled > 600.0 && !c.bay).count(),
            t0.elapsed().as_secs_f32()
        );
        let f = &w.economy.market.food.today;
        println!("  lunches {} (walked out {}), lunch shopping {}, out to lunch now {}", f.lunches, f.lunch_walks, f.lunch_shopping, w.economy.market.lunch_out.len());
        println!("  people famished (satiety < 0.25) mean {:.0}, exhausted at work mean {:.0}, hunger days today {}", hungry_sum as f32 / samples.max(1) as f32, exhausted_sum as f32 / samples.max(1) as f32, w.citizens.values().filter(|c| c.satiety < 0.25).count());
        let n = hungry_sum.max(1) as f32 / 100.0;
        println!("  the famished: employed {:.0}%, at work {:.0}%, at home {:.0}%, pantry empty {:.0}%, child/retiree {:.0}%, no home {:.0}%", fam[0] as f32 / n, fam[1] as f32 / n, fam[2] as f32 / n, fam[3] as f32 / n, fam[4] as f32 / n, fam[5] as f32 / n);
        commutes.sort_unstable();
        let q = |f: f32| commutes.get(((commutes.len() as f32 * f) as usize).min(commutes.len().saturating_sub(1))).copied().unwrap_or(0);
        println!("  commutes to work arrived {}: median {} min, p75 {}, p90 {}, p99 {}; still under way {}", commutes.len(), q(0.5), q(0.75), q(0.9), q(0.99), since.len());
        let mut kinds: Vec<_> = day_kinds.into_iter().collect();
        kinds.sort_by_key(|x| std::cmp::Reverse(x.1 .0));
        let line: Vec<String> = kinds.iter().map(|(k, (a, b))| format!("{k} {:.0}% of {a}", pct(*b, *a))).collect();
        println!("  by kind (shift-hours): {}", line.join(", "));
        let mut why: Vec<_> = day_why.into_iter().collect();
        why.sort_by_key(|x| std::cmp::Reverse(x.1));
        let away: usize = why.iter().map(|x| x.1).sum();
        let line: Vec<String> = why.iter().take(14).map(|(k, n)| format!("{k} {:.0}%", pct(*n, away))).collect();
        println!("  away because: {}", line.join(", "));
    }
}

fn pct(a: usize, b: usize) -> f32 {
    a as f32 * 100.0 / b.max(1) as f32
}

type Tally = (usize, usize, BTreeMap<String, (usize, usize)>, BTreeMap<String, usize>);

/// Who is due at work now and who is there; why the rest are not.
fn attendance(w: &World) -> Tally {
    let hour = w.clock.hour() as u8;
    let driving: BTreeSet<_> = w.economy.crews.drivers.values().copied().collect();
    let (mut due, mut inn) = (0, 0);
    let mut kinds: BTreeMap<String, (usize, usize)> = BTreeMap::new();
    let mut why: BTreeMap<String, usize> = BTreeMap::new();
    for (id, c) in w.citizens.iter() {
        let Some(wk) = c.work else { continue };
        let Some(b) = w.buildings.get(wk) else { continue };
        if b.business.as_ref().is_some_and(|z| z.closed) || !b.shift_of(c.seed, c.role).contains(hour) {
            continue;
        }
        due += 1;
        let kind = w.workplace_of(wk).map_or("?".to_string(), |k| format!("{k:?}"));
        let e = kinds.entry(kind).or_default();
        e.0 += 1;
        let at = c.inside == Some(wk) || matches!(c.activity, Activity::Working) || driving.contains(&id);
        if at {
            inn += 1;
            e.1 += 1;
            continue;
        }
        let mut k = match &c.activity {
            Activity::Traveling { purpose, .. } | Activity::Driving { purpose, .. } | Activity::Passenger { purpose, .. } => format!("trip:{purpose:?}"),
            Activity::Visiting(v) => format!("in:{:?}", w.buildings.get(*v).map(|b| b.land_use)),
            a => a.label().to_string(),
        };
        if c.asleep {
            k.push_str("+asleep");
        } else if c.wakefulness < EXHAUSTED * 0.5 {
            k.push_str("+exhausted");
        } else if c.wakefulness < TIRED {
            k.push_str("+tired");
        }
        if c.satiety < 0.45 {
            k.push_str("+hungry");
        }
        *why.entry(k).or_default() += 1;
    }
    (due, inn, kinds, why)
}
