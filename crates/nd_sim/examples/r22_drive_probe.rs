//! [r22-traffic] Where a car trip's time goes, and how people travel, over
//! a run of a save: every trip door to door by mode, and each car trip
//! split tick by tick into its parts (walk to the car, waiting to pull
//! out, driving free, queued behind cars, at a red, yielding, exit full,
//! waiting to change lanes, pulling up, hunting a space, walk from the
//! car), the route against the crow line, the hourly road occupancy, cars
//! per household, population and treasury. Not part of the game.
//!
//! cargo run --profile fast -p nd_sim --example r22_drive_probe -- <save.ron> [ticks] [warm-up ticks]
use nd_minds::RuleBasedMind;
use nd_sim::citizens::{Activity, TripMode};
use nd_sim::traffic::Wait;
use nd_sim::{CitizenId, Errand, World};
use std::collections::{BTreeMap, HashMap};

const PARTS: [&str; 16] = [
    "walk_to_car", "pull_out", "free", "queued", "red", "yield", "exit_full", "lane_chg", "arriving", "other_wait", "search", "walk_after", "passenger", "pre_drive", "post_drive", "other",
];

#[derive(Default, Clone)]
struct Acc {
    started: u64,
    mode: Option<TripMode>,
    dist: f32,
    parts: [u32; 16],
    route_m: f32,
    hour: u64,
    est: f32,
}

#[derive(Default)]
struct Done {
    n: u32,
    minutes: f64,
    dist: f64,
    parts: [f64; 16],
    route_m: f64,
    routed: u32,
    mins: Vec<f32>,
    est: f64,
}

impl Done {
    fn add(&mut self, a: &Acc, minutes: f32) {
        self.n += 1;
        self.minutes += minutes as f64;
        self.dist += a.dist as f64;
        for k in 0..16 {
            self.parts[k] += a.parts[k] as f64;
        }
        if a.route_m > 0.0 {
            self.route_m += a.route_m as f64;
            self.routed += 1;
        }
        self.est += a.est as f64;
        self.mins.push(minutes);
    }
    fn line(&mut self, label: &str, parts: bool) {
        if self.n == 0 {
            println!("  {label:<14} none");
            return;
        }
        self.mins.sort_by(|a, b| a.total_cmp(b));
        let n = self.n as f64;
        let med = self.mins[self.mins.len() / 2];
        let p90 = self.mins[(self.mins.len() * 9 / 10).min(self.mins.len() - 1)];
        print!("  {label:<14} n {:>6} mean {:>6.1} min (med {med:.0}, p90 {p90:.0}) crow {:>5.0} m", self.n, self.minutes / n, self.dist / n);
        if self.routed > 0 {
            print!(" route {:.0} m ({:.2}x crow)", self.route_m / self.routed as f64, self.route_m / self.routed as f64 / (self.dist / n).max(1.0));
        }
        if self.est > 0.0 {
            print!(" est {:.1}", self.est / n);
        }
        println!();
        if parts {
            let s: Vec<String> = (0..16).filter(|&k| self.parts[k] > 0.0).map(|k| format!("{} {:.1}", PARTS[k], self.parts[k] / n)).collect();
            println!("      {}", s.join(" | "));
        }
    }
}

fn part(w: &World, id: CitizenId) -> usize {
    let c = &w.citizens[id];
    match &c.activity {
        Activity::Traveling { .. } if c.to_car.is_some() => 0,
        Activity::Traveling { .. } if c.commute.drive_since > 0 => 11,
        Activity::Traveling { .. } => 13,
        Activity::Passenger { .. } => 12,
        Activity::Driving { car, .. } => {
            let Some(v) = w.traffic.cars.get(*car) else { return 15 };
            if matches!(v.errand, Errand::Search { .. } | Errand::ToLot(_) | Errand::ToKerb) {
                return 10;
            }
            if v.entering {
                return 1;
            }
            match v.wait {
                Wait::Free => 2,
                Wait::Leader => 3,
                Wait::Signal => 4,
                Wait::Yield => 5,
                Wait::ExitFull => 6,
                Wait::LaneChange => 7,
                Wait::Arriving => 8,
                Wait::Entering => 1,
                _ => 9,
            }
        }
        _ if c.commute.drive_since > 0 => 14,
        _ => 15,
    }
}

fn bucket(d: f32) -> &'static str {
    match d as u32 {
        0..=499 => "car <500m",
        500..=999 => "car 500-1000",
        1000..=1999 => "car 1-2km",
        _ => "car 2km+",
    }
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let ticks: u64 = args.get(2).and_then(|s| s.parse().ok()).unwrap_or(1440);
    let t0 = std::time::Instant::now();
    let mut w = World::read_save(&args[1]).expect("load");
    eprintln!("loaded in {:.1}s", t0.elapsed().as_secs_f32());
    // Optional warm-up (not recorded): a save from before a learned figure
    // (the drive overhead) starts with it at zero.
    let warm: u64 = args.get(3).and_then(|s| s.parse().ok()).unwrap_or(0);
    {
        let mut minds = RuleBasedMind::default();
        for _ in 0..warm {
            w.tick(&mut minds);
        }
    }
    let pop0 = w.citizens.len();
    let treas0 = w.economy.treasury;
    let owners = |w: &World| {
        let mut hh: HashMap<nd_sim::HouseholdId, u32> = HashMap::new();
        let mut cars = 0;
        for (_, c) in w.citizens.iter() {
            if let Some(h) = c.household {
                let e = hh.entry(h).or_default();
                if c.owns_car && c.car.is_some() {
                    *e += 1;
                    cars += 1;
                }
            }
        }
        let carless = hh.values().filter(|&&n| n == 0).count();
        (hh.len(), cars, carless)
    };
    let (h0, c0, l0) = owners(&w);
    println!("start day {} {:02}:{:02} pop {} treasury {:.0} households {} cars {} ({:.2}/household, {:.0}% car-free) overhead {:.1}", w.clock.day(), w.clock.hour(), w.clock.minute_of_day() % 60, pop0, treas0, h0, c0, c0 as f32 / h0.max(1) as f32, l0 as f32 * 100.0 / h0.max(1) as f32, w.vehicles.stats.drive_overhead);
    let t_start = w.clock.tick;
    let mut errands: BTreeMap<(u64, &'static str), u64> = BTreeMap::new();
    let mut failed = 0u32;
    let mut minds = RuleBasedMind::default();
    let mut live: HashMap<CitizenId, Acc> = HashMap::new();
    let mut by_mode: BTreeMap<String, Done> = BTreeMap::new();
    let mut cars: BTreeMap<&'static str, Done> = BTreeMap::new();
    let mut car_hour: BTreeMap<u64, Done> = BTreeMap::new();
    // Per hour: samples, private cars on the road, standing (v<0.5), moving speed sum.
    let mut hourly: BTreeMap<u64, (u32, u64, u64, f64, u64)> = BTreeMap::new();
    let started = std::time::Instant::now();
    for k in 0..ticks {
        w.tick(&mut minds);
        let tick = w.clock.tick;
        let ids: Vec<CitizenId> = w.citizens.keys().collect();
        let mut seen = std::collections::HashSet::new();
        for id in ids {
            let c = &w.citizens[id];
            if let Some(mode) = c.commute.mode {
                seen.insert(id);
                let fresh = live.get(&id).is_none_or(|a| a.started != c.commute.started);
                if fresh {
                    if let Some(a) = live.remove(&id) {
                        let m = tick.saturating_sub(a.started) as f32;
                        if a.started >= t_start {
                            failed += finish(&a, m, &mut by_mode, &mut cars, &mut car_hour);
                        }
                    }
                    live.insert(id, Acc { started: c.commute.started, mode: Some(mode), dist: c.commute.distance, hour: w.clock.hour(), ..Default::default() });
                }
                let p = part(&w, id);
                let route = match &w.citizens[id].activity {
                    Activity::Driving { car, .. } => w.traffic.cars.get(*car).filter(|v| v.idx == 0 && v.route.len() > 1).map(|v| v.route.iter().map(|&l| w.traffic.net.lanes[l as usize].length).sum::<f32>()),
                    _ => None,
                };
                let est = w.citizens[id].commute.expected_drive;
                let a = live.get_mut(&id).unwrap();
                a.parts[p] += 1;
                if let Some(r) = route {
                    if a.route_m == 0.0 {
                        a.route_m = r;
                    }
                }
                if est > 0.0 && a.est == 0.0 {
                    a.est = est;
                }
            }
        }
        let gone: Vec<CitizenId> = live.keys().filter(|id| !seen.contains(id)).copied().collect();
        for id in gone {
            let a = live.remove(&id).unwrap();
            let m = tick.saturating_sub(a.started) as f32;
            if a.started >= t_start {
                failed += finish(&a, m, &mut by_mode, &mut cars, &mut car_hour);
            }
        }
        if k % 5 == 0 {
            let h = hourly.entry(w.clock.hour()).or_default();
            h.0 += 1;
            for c in w.traffic.cars.values() {
                if k % 60 == 0 && (c.owned.is_none() || c.bus.is_some()) {
                    let e = if c.bus.is_some() { "BUS" } else if c.cargo.is_some() { "FREIGHT" } else { match c.errand { Errand::Haul { .. } | Errand::Return(_) => "FLEET", Errand::Taxi(_) => "TAXI", Errand::Through => "THROUGH", _ => "OTHERVEH" } };
                    let e = if c.stalled > 300.0 { match e { "BUS" => "BUS_stuck", "FREIGHT" => "FREIGHT_stuck", "FLEET" => "FLEET_stuck", "THROUGH" => "THROUGH_stuck", _ => "OTHER_stuck" } } else { e };
                    *errands.entry((w.clock.hour(), e)).or_default() += 1;
                }
                if c.owned.is_none() || c.bus.is_some() {
                    continue;
                }
                if k % 60 == 0 {
                    let e = match c.errand {
                        Errand::Trip => if c.stalled > 300.0 { "trip_stuck" } else { "trip" },
                        Errand::Search { .. } | Errand::ToLot(_) | Errand::ToKerb => if c.stalled > 300.0 { "hunt_stuck" } else { "hunt" },
                        Errand::Deliver => "deliver",
                        Errand::Sale(_) => "sale",
                        Errand::Leave => "leave",
                        _ => "other",
                    };
                    *errands.entry((w.clock.hour(), e)).or_default() += 1;
                }
                h.1 += 1;
                if c.v < 0.5 {
                    h.2 += 1;
                } else {
                    h.3 += c.v as f64;
                    h.4 += 1;
                }
            }
        }
        if k % 240 == 239 {
            eprintln!("  {} ticks {:.0}s", k + 1, started.elapsed().as_secs_f32());
        }
    }
    println!("-- trips finished over {ticks} ticks, by mode (door to door, clock minutes)");
    for (m, d) in by_mode.iter_mut() {
        d.line(m, false);
    }
    println!("-- car trips (driver; passengers under car_lift) by crow distance: parts in minutes per trip");
    for (m, d) in cars.iter_mut() {
        d.line(m, true);
    }
    println!("-- car trips (driver) by the hour they began");
    for (h, d) in car_hour.iter_mut() {
        d.line(&format!("{h:02}h"), false);
    }
    println!("-- private cars on the road by hour (mean count, % standing, moving speed m/s)");
    for (h, (n, on, st, sp, mv)) in &hourly {
        println!("  {h:02}h cars {:>6.0} standing {:>4.1}% speed {:.1}", *on as f64 / *n as f64, *st as f64 * 100.0 / (*on).max(1) as f64, sp / (*mv).max(1) as f64);
    }
    println!("-- private cars on the road by errand, on the hour");
    let mut by_h: BTreeMap<u64, Vec<String>> = BTreeMap::new();
    for ((h, e), n) in &errands {
        by_h.entry(*h).or_default().push(format!("{e} {n}"));
    }
    for (h, v) in by_h {
        println!("  {h:02}h {}", v.join(", "));
    }
    println!("car trips whose drive never started (walked to the car, then went another way): {failed}");
    let (h1, c1, l1) = owners(&w);
    let st = &w.vehicles.stats;
    println!("end day {} pop {} ({:+}) treasury {:.0} ({:+.0}) households {} cars {} ({:.2}/household, {:.0}% car-free) overhead {:.1} bought {} sold {}", w.clock.day(), w.citizens.len(), w.citizens.len() as i64 - pop0 as i64, w.economy.treasury, w.economy.treasury - treas0, h1, c1, c1 as f32 / h1.max(1) as f32, l1 as f32 * 100.0 / h1.max(1) as f32, st.drive_overhead, st.bought_today, st.sold_today);
    println!("trips_today {:?} yesterday {:?}", st.trips_today, st.trips_yesterday);
    eprintln!("ran in {:.0}s", started.elapsed().as_secs_f32());
}

fn finish(a: &Acc, m: f32, by_mode: &mut BTreeMap<String, Done>, cars: &mut BTreeMap<&'static str, Done>, car_hour: &mut BTreeMap<u64, Done>) -> u32 {
    let Some(mode) = a.mode else { return 0 };
    let drove = (1..=10).any(|k| a.parts[k] > 0);
    let no_drive = mode == TripMode::Car && a.parts[12] == 0 && !drove;
    let lift = a.parts[12] > 0;
    let key = if mode == TripMode::Car && lift { "car_lift".to_string() } else if no_drive { "car_no_drive".to_string() } else { format!("{mode:?}").to_lowercase() };
    by_mode.entry(key).or_default().add(a, m);
    if mode == TripMode::Car && !lift && !no_drive {
        cars.entry(bucket(a.dist)).or_default().add(a, m);
        cars.entry("car all").or_default().add(a, m);
        car_hour.entry(a.hour).or_default().add(a, m);
    }
    no_drive as u32
}
