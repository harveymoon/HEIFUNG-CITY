//! [r21-trips] Where a cab's time goes on a save: every cab job (to a
//! pickup, carrying a fare) from start to end: ticks, metres driven, crow
//! distance, route length when sent, ticks standing and why, and where
//! cabs stand. Not part of the game.
//!
//! cargo run --profile fast -p nd_sim --example r21_taxi_probe -- <save.ron> [ticks]
use nd_minds::RuleBasedMind;
use nd_sim::taxi::{CabJob, CabPlace};
use nd_sim::World;
use std::collections::{BTreeMap, HashMap};

#[derive(Default)]
struct Job {
    kind: &'static str,
    start: u64,
    from: nd_sim::Vec2,
    last: nd_sim::Vec2,
    metres: f32,
    still: u32,
    ticks: u32,
    route_m: f32,
    waits: BTreeMap<String, u32>,
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let ticks: u64 = args.get(2).and_then(|s| s.parse().ok()).unwrap_or(720);
    let mut w = World::read_save(&args[1]).expect("load");
    let mut minds = RuleBasedMind::default();
    let mut live: HashMap<nd_sim::taxi::CabId, Job> = HashMap::new();
    let mut done: BTreeMap<&'static str, (u32, f64, f64, f64, f64, f64, BTreeMap<String, u64>)> = BTreeMap::new();
    let mut spots: HashMap<(i32, i32), u32> = HashMap::new();
    println!("cabs {} companies {} requests {}", w.taxis.cabs.len(), w.taxi_companies().len(), w.taxis.requests.len());
    for c in w.taxi_companies() {
        println!("  company {:?} {} at {:?} fleet {}", c, w.buildings[c].name, w.building_lot(c).map(|l| l.center), w.taxis.fleet_size(c));
    }
    let mut samples = 0;
    let mut prev_req: Vec<nd_sim::CitizenId> = w.taxis.requests.iter().map(|r| r.rider).collect();
    let mut gone: BTreeMap<String, u32> = BTreeMap::new();
    let mut gave0 = w.taxis.stats.gave_up_today;
    for _ in 0..ticks {
        w.tick(&mut minds);
        {
            let now: Vec<nd_sim::CitizenId> = w.taxis.requests.iter().map(|r| r.rider).collect();
            let gave = w.taxis.stats.gave_up_today.saturating_sub(gave0);
            gave0 = w.taxis.stats.gave_up_today;
            let mut left = 0;
            for r in prev_req.iter().filter(|r| !now.contains(r)) {
                left += 1;
                let aboard = w.taxis.cab_for(*r).is_some_and(|c| matches!(w.taxis.cabs[c].job, CabJob::Fare { .. }));
                let key = if aboard {
                    "boarded".to_string()
                } else {
                    match w.citizens.get(*r) {
                        None => "citizen gone".into(),
                        Some(c) => format!("{:?} leg {:?}", std::mem::discriminant(&c.activity), c.transit.map(|t| format!("{:?}", t.leg).chars().take(12).collect::<String>())),
                    }
                };
                *gone.entry(key).or_default() += 1;
            }
            let _ = left;
            *gone.entry("(gave up counted)".into()).or_default() += gave;
            prev_req = now;
        }
        let ids: Vec<_> = w.taxis.cabs.keys().collect();
        for id in ids {
            let cab = w.taxis.cabs[id];
            let kind = match cab.job {
                CabJob::Pickup { .. } => "pickup",
                CabJob::Fare { .. } => "fare",
                CabJob::ToRank { .. } => "to_rank",
                CabJob::ToYard => "to_yard",
                _ => "",
            };
            let car = match cab.place {
                CabPlace::Road(car) => w.traffic.cars.get(car),
                _ => None,
            };
            let same = live.get(&id).is_some_and(|j| j.kind == kind && j.start == cab.since);
            if !same {
                if let Some(j) = live.remove(&id) {
                    let e = done.entry(j.kind).or_default();
                    e.0 += 1;
                    e.1 += j.ticks as f64;
                    e.2 += j.metres as f64;
                    e.3 += j.from.distance(j.last) as f64;
                    e.4 += j.still as f64;
                    e.5 += j.route_m as f64;
                    for (k, n) in j.waits {
                        *e.6.entry(k).or_default() += n as u64;
                    }
                }
                if !kind.is_empty() {
                    let p = car.map_or(cab.last_pos, |c| c.pos);
                    let route_m = match (cab.place, car) {
                        (CabPlace::Road(id), Some(c)) => w.traffic.route_metres(id, &c.route[c.idx..], c.s_end),
                        _ => 0.0,
                    };
                    live.insert(id, Job { kind, start: cab.since, from: p, last: p, route_m, ..Default::default() });
                }
            }
            if let (Some(j), Some(c)) = (live.get_mut(&id), car) {
                j.ticks += 1;
                j.metres += c.pos.distance(j.last);
                j.last = c.pos;
                if c.v < 0.5 {
                    j.still += 1;
                    *j.waits.entry(format!("{:?}", c.wait)).or_default() += 1;
                    *spots.entry(((c.pos.x / 50.0).floor() as i32, (c.pos.y / 50.0).floor() as i32)).or_default() += 1;
                }
            } else if let Some(j) = live.get_mut(&id) {
                j.ticks += 1;
                *j.waits.entry(format!("parked_{}", cab.place.label())).or_default() += 1;
            }
        }
        samples += 1;
        if samples % 240 == 0 {
            let on_road = w.taxis.cabs.values().filter(|c| matches!(c.place, CabPlace::Road(_))).count();
            eprintln!("tick {samples} {:02}:{:02} cabs {} on road {} requests {} (no cab {}) rides {} gave up {}", w.clock.minute_of_day() / 60, w.clock.minute_of_day() % 60, w.taxis.cabs.len(), on_road, w.taxis.requests.len(), w.taxis.requests.iter().filter(|r| r.cab.is_none()).count(), w.taxis.stats.rides_today, w.taxis.stats.gave_up_today);
        }
    }
    println!("finished jobs (n, mean ticks, mean metres driven, mean crow start->end, mean ticks standing, mean route m when sent | standing by wait):");
    for (k, e) in &done {
        let n = e.0.max(1) as f64;
        println!("  {k:<8} n {:4} ticks {:6.1} driven {:6.0} m crow {:5.0} m still {:5.1} route {:6.0} m | {:?}", e.0, e.1 / n, e.2 / n, e.3 / n, e.4 / n, e.5 / n, e.6);
    }
    let mut v: Vec<_> = spots.into_iter().collect();
    v.sort_by(|a, b| b.1.cmp(&a.1));
    println!("where cabs stand (cab-ticks per 50 m cell): {:?}", v.iter().take(15).map(|((x, y), n)| ((x * 50 + 25, y * 50 + 25), *n)).collect::<Vec<_>>());
    println!("rides today {} gave up today {}", w.taxis.stats.rides_today, w.taxis.stats.gave_up_today);
    println!("requests left the queue: {gone:?}");
    println!("taxi trips begun today {}", w.vehicles.stats.trips_today[nd_sim::citizens::TripMode::Taxi.index()]);
    println!("pace {:.1} m/tick fare {:.0} ticks pickup {:.0} ticks", w.taxis.pace, w.taxis.fare_ticks, w.taxis.pickup_ticks);
}
