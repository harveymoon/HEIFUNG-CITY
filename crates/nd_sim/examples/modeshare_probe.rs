//! [r18-motion] Mode share on a save: at load and over `hours` (trips begun
//! by mode, every 6 hours and in all), where the car owners' cars stand
//! (by the owner, by the owner's home, elsewhere, pound or clamped), why
//! owners who could drive did not, and the day's numbers (people, treasury,
//! bike trips done and their mean minutes, riders standing, bike jams).
//!
//! cargo run --profile fast -p nd_sim --example modeshare_probe -- save.ron [hours]

use nd_sim::citizens::{TravelMode, TripMode};
use nd_sim::vehicle::{CarPlace, ParkKind};
use nd_sim::World;
use std::collections::HashMap;

const MODES: [TripMode; 9] = [TripMode::Walk, TripMode::Bike, TripMode::Bus, TripMode::Train, TripMode::Car, TripMode::Subway, TripMode::Taxi, TripMode::Ferry, TripMode::Cable];

fn share(n: &[u32]) -> String {
    let tot: u32 = MODES.iter().map(|m| n[m.index()]).sum();
    let mut s = format!("{tot} trips:");
    for m in MODES {
        let k = n[m.index()];
        if k > 0 {
            s += &format!(" {:?} {:.1}%", m, k as f64 * 100.0 / tot.max(1) as f64);
        }
    }
    s
}

fn cars(w: &World) -> String {
    let (mut owners, mut by_owner, mut by_home, mut elsewhere, mut pound, mut booted, mut driving, mut dealer) = (0, 0, 0, 0, 0, 0, 0, 0);
    let mut stranded_home = 0;
    for (_, c) in w.citizens.iter() {
        let Some(vid) = c.car.filter(|_| c.owns_car) else { continue };
        let Some(car) = w.vehicles.cars.get(vid) else { continue };
        owners += 1;
        match car.place {
            CarPlace::Parked(s) => {
                if matches!(s.kind, ParkKind::Pound | ParkKind::Hooked) {
                    pound += 1;
                    continue;
                }
                if s.kind == ParkKind::Dealer {
                    dealer += 1;
                    continue;
                }
                if s.booted {
                    booted += 1;
                }
                let home = c.home.and_then(|h| w.building_entrance(h));
                let near_home = home.is_some_and(|h| h.distance(s.pos) <= 320.0);
                if s.pos.distance(c.pos) <= 320.0 {
                    by_owner += 1;
                } else if near_home {
                    by_home += 1;
                } else {
                    elsewhere += 1;
                }
                if !near_home && c.inside.is_some() && c.inside == c.home {
                    stranded_home += 1;
                }
            }
            _ => driving += 1,
        }
    }
    let bikes = w.citizens.values().filter(|c| c.owns_bike).count();
    let adults = w.citizens.values().filter(|c| c.age >= 18).count();
    format!("people {} (adults {adults}), bike owners {bikes}, car owners {owners}: car within reach of the owner {by_owner}, by home (owner away) {by_home}, elsewhere {elsewhere} (of which owner at home {stranded_home}), driving {driving}, pound/towed {pound}, clamped {booted}, at a dealer {dealer}", w.citizens.len())
}

/// The cars beyond reach of the owner and of the owner's home: where they
/// stand, how far from home, how long, and whether the owner is home.
fn far_cars(w: &World) {
    let mut kinds: HashMap<String, u32> = HashMap::new();
    let mut dist = Vec::new();
    let mut hours = Vec::new();
    let (mut at_work, mut home_room, mut n) = (0, 0, 0);
    for (_, c) in w.citizens.iter() {
        let Some(vid) = c.car.filter(|_| c.owns_car) else { continue };
        let Some(car) = w.vehicles.cars.get(vid) else { continue };
        let CarPlace::Parked(s) = car.place else { continue };
        if matches!(s.kind, ParkKind::Pound | ParkKind::Hooked | ParkKind::Dealer) {
            continue;
        }
        let Some(door) = c.home.and_then(|h| w.building_entrance(h)) else { continue };
        if s.pos.distance(door) <= 320.0 || s.pos.distance(c.pos) <= 320.0 {
            continue;
        }
        n += 1;
        *kinds.entry(format!("{:?}", s.kind)).or_default() += 1;
        dist.push(s.pos.distance(door));
        hours.push((w.clock.tick.saturating_sub(s.since)) as f32 / 60.0);
        if c.work.is_some_and(|wk| s.building == Some(wk) || w.building_entrance(wk).is_some_and(|e| e.distance(s.pos) < 320.0)) {
            at_work += 1;
        }
        if c.home.and_then(|h| w.buildings.get(h)).is_some_and(|b| !b.is_parking() && b.parking_free() > 0) {
            home_room += 1;
        }
    }
    dist.sort_by(|a, b| a.total_cmp(b));
    hours.sort_by(|a, b| a.total_cmp(b));
    let q = |v: &Vec<f32>, f: f32| v.get(((v.len() as f32 - 1.0) * f) as usize).copied().unwrap_or(0.0);
    let mut k: Vec<_> = kinds.into_iter().collect();
    k.sort();
    println!(
        "  far cars {n}: by kind {:?} | from home m p25 {:.0} p50 {:.0} p90 {:.0} | parked hours p25 {:.1} p50 {:.1} p90 {:.1} | by the owner's work {at_work} | home building has a free space {home_room}",
        k,
        q(&dist, 0.25),
        q(&dist, 0.5),
        q(&dist, 0.9),
        q(&hours, 0.25),
        q(&hours, 0.5),
        q(&hours, 0.9)
    );
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let src = args.get(1).cloned().expect("save path");
    let hours: u64 = args.get(2).and_then(|s| s.parse().ok()).unwrap_or(24);
    let mut w = World::read_save(&src).expect("load");
    let mut minds = nd_minds::RuleBasedMind::default();
    let start = w.clock.tick;
    let travelling = |w: &World| {
        let mut m: HashMap<&'static str, u32> = HashMap::new();
        for c in w.citizens.values() {
            if c.activity.is_traveling() {
                *m.entry(if c.mode == TravelMode::Bike { "bike" } else { "foot" }).or_default() += 1;
            }
        }
        let driving = w.traffic.cars.len();
        let mut why: HashMap<String, u32> = HashMap::new();
        for c in w.citizens.values() {
            if let nd_sim::Activity::Traveling { purpose, .. } = &c.activity {
                if c.mode == TravelMode::Bike {
                    let k = format!("{:?}", purpose);
                    *why.entry(k.split('(').next().unwrap_or("").to_string()).or_default() += 1;
                }
            }
        }
        let mut why: Vec<_> = why.into_iter().collect();
        why.sort_by(|a, b| b.1.cmp(&a.1));
        format!("on the move now: riding {} on foot {} vehicles on the roads {} | riders by purpose {:?}", m.get("bike").unwrap_or(&0), m.get("foot").unwrap_or(&0), driving, why)
    };
    println!("loaded {src}: day {} {:02}:{:02} people {} treasury {:.0}", w.clock.day(), w.clock.hour(), w.clock.minute_of_day() % 60, w.citizens.len(), w.economy.treasury);
    println!("  yesterday (saved stats) {}", share(&w.vehicles.stats.trips_yesterday));
    println!("  today so far (saved) {}", share(&w.vehicles.stats.trips_today));
    println!("  {}", cars(&w));
    far_cars(&w);
    println!("  {}", travelling(&w));
    let mut total = [0u32; 16];
    let mut chunk = [0u32; 16];
    let mut last = w.vehicles.stats.trips_today;
    let mut samples = (0u64, 0u64);
    // Standing riders: at a stop (a light, a zebra), held by a bike ahead,
    // queued behind a stop, wheeling, other.
    let mut why_still = [0u64; 4];
    let mut jam_ticks = 0u64;
    let end = start + hours * 60;
    let (crash0, coll0) = (w.driving.crashes_total, w.peds.collisions_total);
    let mut incidents = [0u32; 16];
    while w.clock.tick < end {
        w.tick(&mut minds);
        w.drain_events();
        if w.clock.minute_of_day() == 1439 {
            for (k, n) in w.services.stats.incidents_today.iter().enumerate().take(16) {
                incidents[k] += n;
            }
        }
        let now = w.vehicles.stats.trips_today;
        for i in 0..now.len().min(16) {
            // The counts roll over at midnight (today -> yesterday).
            let d = if now[i] >= last[i] { now[i] - last[i] } else { now[i] };
            total[i] += d;
            chunk[i] += d;
        }
        last = now;
        if w.clock.tick % 10 == 0 {
            let mut cells: HashMap<(i32, i32), u32> = HashMap::new();
            for (id, c) in w.citizens.iter() {
                if c.mode == TravelMode::Bike && c.activity.is_traveling() {
                    samples.0 += 1;
                    if c.pos.distance(c.prev_pos) < 0.05 {
                        samples.1 += 1;
                        let r = w.peds.riders.get(&id);
                        let k = if r.is_some_and(|r| r.waiting.is_some()) {
                            0
                        } else if r.is_some_and(|r| r.queue > 0) {
                            2
                        } else if r.is_some_and(|r| r.held > 0) {
                            1
                        } else {
                            3
                        };
                        why_still[k] += 1;
                        *cells.entry(((c.pos.x / 20.0).floor() as i32, (c.pos.y / 20.0).floor() as i32)).or_default() += 1;
                    }
                }
            }
            // A bike jam: 6 or more riders standing in one 20 m square.
            jam_ticks += cells.values().filter(|&&k| k >= 6).count() as u64;
        }
        if (w.clock.tick - start) % 360 == 0 {
            println!("  +{:>2} h ({:02}:00) {} | {}", (w.clock.tick - start) / 60, w.clock.hour(), share(&chunk), travelling(&w));
            println!("        {}", cars(&w));
            far_cars(&w);
            chunk = [0; 16];
        }
    }
    let st = samples.1.max(1) as f64 / 100.0;
    println!("standing riders: at a stop {:.0}%, held by a bike ahead {:.0}%, queued behind a stop {:.0}%, other {:.0}%", why_still[0] as f64 / st, why_still[1] as f64 / st, why_still[2] as f64 / st, why_still[3] as f64 / st);
    println!("car crashes {} | walkers/riders hit {} | emergency calls by kind (day's tallies at 23:59) {:?}", w.driving.crashes_total - crash0, w.peds.collisions_total - coll0, &incidents[..3]);
    {
        // The day's books (the run starts at midnight: yesterday is the run's day).
        let l = &w.economy.ledger;
        let v: Vec<String> = nd_sim::economy::Flow::ALL.iter().enumerate().filter(|(i, _)| l.yesterday[*i].abs() > 1.0).map(|(i, f)| format!("{:?} {:.0}", f, l.yesterday[i])).collect();
        println!("ledger yesterday: {}", v.join(", "));
        let mut items: Vec<String> = l.items_yesterday.iter().filter(|e| e.amount.abs() > 300.0).map(|e| format!("{:?}/{:?} {:.0} x{}", e.flow, e.item, e.amount, e.count)).collect();
        items.sort();
        println!("ledger items yesterday: {}", items.join(" | "));
    }
    let bike_bit = nd_sim::travel_log::mode_bit(TripMode::Bike);
    let (mut n, mut mins) = (0u32, 0u64);
    for (id, _) in w.citizens.iter() {
        for t in w.travel.trips(id) {
            if t.depart < start || !t.done || t.modes & bike_bit == 0 || t.events & nd_sim::travel_log::ev::CUT != 0 {
                continue;
            }
            n += 1;
            mins += t.minutes as u64;
        }
    }
    println!("over {hours} h: {}", share(&total));
    println!(
        "after {hours} h: day {} {:02}:{:02} people {} treasury {:.0} | bike trips done {} mean {:.1} min | riders standing {:.1}% | bike jams (20 m squares with 6+ standing riders, summed every 10th tick) {}",
        w.clock.day(),
        w.clock.hour(),
        w.clock.minute_of_day() % 60,
        w.citizens.len(),
        w.economy.treasury,
        n,
        if n > 0 { mins as f64 / n as f64 } else { 0.0 },
        samples.1 as f64 * 100.0 / samples.0.max(1) as f64,
        jam_ticks
    );
}
