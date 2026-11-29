//! [r18-transit] Where transit riders' time goes, line by line, on a save:
//! every transit mode's lines (length, round trip, vehicles, headway,
//! riders, load), each line's shape (twists, doubling back, stop spacing,
//! catchment, overlap with other lines), what its buses spend their time
//! on (moving, at stops, at lights, in queues), and, over a run, every
//! trip door to door split into its parts (walk to the stop, wait, ride,
//! change, walk at the end) against driving and cycling the same distance.
//! Not part of the game.
//!
//! cargo run --profile fast -p nd_sim --example transit_r18_probe -- <save.ron> [ticks] [-quiet]
use nd_minds::RuleBasedMind;
use nd_sim::citizens::{Activity, Purpose, TripMode};
use nd_sim::transit::{RouteId, TransitLeg};
use nd_sim::traffic::Wait;
use nd_sim::{CitizenId, Vec2, World};
use std::collections::{BTreeMap, HashMap};

/// Parts of a trip, by index.
const PARTS: [&str; 9] = ["walk_to", "wait", "ride", "change_walk", "change_wait", "walk_end", "drive", "move", "other"];

#[derive(Default, Clone)]
struct Acc {
    started: u64,
    mode: Option<TripMode>,
    dist: f32,
    purpose: Option<Purpose>,
    parts: [u32; 9],
    boardings: u32,
    first_line: Option<String>,
    gave_up: bool,
    was_waiting: bool,
    wait_line: Option<String>,
    wait_stop: Option<(String, usize)>,
    wait_since: u64,
    last: Option<Vec2>,
    travelled: f32,
    still: u32,
    moving_ticks: u32,
}

#[derive(Default)]
struct Done {
    n: u32,
    minutes: f64,
    dist: f64,
    parts: [f64; 9],
    boardings: u32,
    changes: u32,
    gave_up: u32,
    mins: Vec<f32>,
    travelled: f64,
    still: f64,
    moving_ticks: f64,
}

impl Done {
    fn add(&mut self, a: &Acc, minutes: f32) {
        self.n += 1;
        self.minutes += minutes as f64;
        self.dist += a.dist as f64;
        for k in 0..9 {
            self.parts[k] += a.parts[k] as f64;
        }
        self.boardings += a.boardings;
        if a.boardings > 1 {
            self.changes += 1;
        }
        if a.gave_up {
            self.gave_up += 1;
        }
        self.mins.push(minutes);
        self.travelled += a.travelled as f64;
        self.still += a.still as f64;
        self.moving_ticks += a.moving_ticks as f64;
    }
    fn line(&mut self, label: &str) {
        if self.n == 0 {
            println!("  {label:<22} none");
            return;
        }
        self.mins.sort_by(|a, b| a.total_cmp(b));
        let n = self.n as f64;
        let med = self.mins[self.mins.len() / 2];
        let p90 = self.mins[(self.mins.len() * 9 / 10).min(self.mins.len() - 1)];
        let parts: Vec<String> = (0..9).filter(|&k| self.parts[k] > 0.0).map(|k| format!("{} {:.1}", PARTS[k], self.parts[k] / n)).collect();
        let route_x = self.travelled / self.dist.max(1.0);
        let speed = self.travelled / (self.moving_ticks - self.still).max(1.0);
        print!("  [path {:.2}x crow, {:.0}% of moving-part ticks stood still, {:.1} m per tick when moving] ", route_x, 100.0 * self.still / self.moving_ticks.max(1.0), speed);
        println!("  {label:<22} n {:5}  mean {:6.1} min (median {:5.0}, p90 {:5.0})  crow {:5.0} m  {:.1} m/min  changes {:3}  gave up {:3} | {}", self.n, self.minutes / n, med, p90, self.dist / n, self.dist / self.minutes.max(1.0), self.changes, self.gave_up, parts.join(", "));
    }
}

fn hm(m: f32) -> String {
    format!("{:.0} min", m)
}

/// Points every `step` metres along a polyline.
fn sample(poly: &[Vec2], step: f32) -> Vec<Vec2> {
    let mut out = Vec::new();
    let mut carry = 0.0;
    for w in poly.windows(2) {
        let (a, b) = (w[0], w[1]);
        let len = a.distance(b);
        let mut t = carry;
        while t < len {
            out.push(a + (b - a) * (t / len.max(1e-6)));
            t += step;
        }
        carry = t - len;
    }
    out
}

fn inventory(w: &World) {
    let secs = w.config.traffic_seconds_per_tick;
    println!("== day {} {:02}:{:02} tick {}  population {}  treasury {:.0}", w.clock.day(), w.clock.minute_of_day() / 60, w.clock.minute_of_day() % 60, w.clock.tick, w.citizens.len(), w.economy.treasury);
    println!("   speeds per tick (sim minute): walk {:.1} m, bike {:.1} m, traffic {} s", w.config.walk_speed, w.config.bike_speed, secs);
    // Bus depots.
    for (id, b) in w.buildings.iter().filter(|(_, b)| b.depot) {
        let out = w.traffic.cars.values().filter(|c| c.bus.as_ref().is_some_and(|x| x.depot == id)).count();
        let lot = w.building_lot(id);
        println!("  depot {:?} {} working {} buses out {} car point {:?} entrance {:?}", id, b.name, b.working_depot(), out, lot.map(|l| l.car_point), w.building_entrance(id));
    }
    // Every line's sampled polyline, for overlaps.
    let samples: Vec<(RouteId, Vec<Vec2>)> = w.transit.routes.iter().map(|(id, r)| (id, r.legs.iter().flat_map(|l| sample(l, 20.0)).collect())).collect();
    // Homes and jobs per building entrance.
    let places: Vec<(Vec2, u32, u32)> = w.buildings.iter().filter_map(|(id, b)| w.building_entrance(id).map(|p| (p, b.residents.len() as u32, b.workers.len() as u32))).collect();
    println!("-- bus lines ({})", w.transit.routes.len());
    for (rid, r) in &w.transit.routes {
        let n = r.stops.len();
        let length: f32 = (0..n).map(|i| r.leg_length(i)).sum();
        let direct: f32 = (0..n).map(|i| r.stops[i].pos.distance(r.stops[(i + 1) % n].pos)).sum();
        let timed = (0..n).filter(|&i| r.leg_minutes(i, secs).1).count();
        let loop_min = r.loop_minutes(secs);
        let peak = r.peak_buses();
        let headway = r.headway_with(secs, peak.max(1));
        let dwell_min = n as f32 * nd_sim::transit::DWELL_SECONDS / secs;
        let moving_min: f32 = loop_min - dwell_min;
        let spacing: Vec<f32> = (0..n).map(|i| r.stops[i].pos.distance(r.stops[(i + 1) % n].pos)).collect();
        let (smin, smax) = spacing.iter().fold((f32::MAX, 0.0f32), |(a, b), &s| (a.min(s), b.max(s)));
        // Span: the farthest two stops apart.
        let mut span = 0.0f32;
        for a in &r.stops {
            for b in &r.stops {
                span = span.max(a.pos.distance(b.pos));
            }
        }
        // Catchment.
        let (mut homes, mut jobs) = (0u32, 0u32);
        for &(p, h, j) in &places {
            if r.stops.iter().any(|s| s.pos.distance(p) <= nd_sim::transit::STOP_REACH) {
                homes += h;
                jobs += j;
            }
        }
        // Overlap with other lines (share of its length within 25 m of another line).
        let mine = &samples.iter().find(|(id, _)| *id == rid).unwrap().1;
        let mut shared: BTreeMap<String, u32> = BTreeMap::new();
        let mut any = 0;
        for p in mine {
            let mut hit = false;
            for (oid, os) in &samples {
                if *oid == rid {
                    continue;
                }
                if os.iter().any(|q| q.distance(*p) < 25.0) {
                    *shared.entry(w.transit.routes[*oid].name.clone()).or_default() += 1;
                    hit = true;
                }
            }
            if hit {
                any += 1;
            }
        }
        // Doubling back: samples within 15 m of a sample at least 300 m away along the line.
        let mut twice = 0;
        for (i, p) in mine.iter().enumerate() {
            if mine.iter().enumerate().any(|(j, q)| (i as i64 - j as i64).unsigned_abs() as usize * 20 >= 300 && q.distance(*p) < 15.0) {
                twice += 1;
            }
        }
        let riders = r.boardings_yesterday();
        let bus_hours = r.bus_minutes_today as f32 / 60.0;
        println!(
            "  {:?} {:<14} two_way {} stops {} | loop {:.0} m ({:.2}x stop-to-stop {:.0} m) span {:.0} m | round trip {} ({timed}/{n} legs timed; dwell {:.0}, moving {:.0}) | buses {} peak {} headway {} min | riders yday {} today {} fare {:.1} | spacing mean {:.0} min {:.0} max {:.0} | catchment homes {} jobs {} | overlap {:.0}% {:?} | own street twice {:.0}%",
            rid,
            r.name,
            r.two_way,
            n,
            length,
            length / direct.max(1.0),
            direct,
            span,
            hm(loop_min),
            dwell_min,
            moving_min,
            r.buses,
            peak,
            headway,
            riders,
            r.riders_today,
            r.fare,
            direct / n.max(1) as f32,
            smin,
            smax,
            homes,
            jobs,
            100.0 * any as f32 / mine.len().max(1) as f32,
            shared.iter().map(|(k, v)| format!("{k} {:.0}%", 100.0 * *v as f32 / mine.len().max(1) as f32)).collect::<Vec<_>>(),
            100.0 * twice as f32 / mine.len().max(1) as f32
        );
        let _ = bus_hours;
        for i in 0..n {
            let (m, t) = r.leg_minutes(i, secs);
            let len = r.leg_length(i);
            let d = r.stops[i].pos.distance(r.stops[(i + 1) % n].pos);
            let s = &r.stops[i].stats;
            let speed = if t && m > 0.0 { len / (m * secs) } else { 0.0 };
            println!("      leg {i:2}{} {:6.0} m drive / {:5.0} m apart ({:4.1}x) {:5.1} min{} {:4.1} m/s | on {:4} off {:4} (yday) | from ({:.0},{:.0})", if r.stops[i].back { "b" } else { " " }, len, d, len / d.max(1.0), m, if t { " " } else { "*" }, speed, s.on_yesterday, s.off_yesterday, r.stops[i].pos.x, r.stops[i].pos.y);
        }
        for p in w.line_problems(rid) {
            println!("      problem: {p}");
        }
        if let Some(h) = w.line_health(rid) {
            println!("      health {:?}: round {:.0} min, buses {}, every {:.0} min, end to end {:?}, homes {} jobs {}, retraced {:.2}", h.grade, h.round_trip_min, h.buses, h.headway_min, h.end_to_end.map(|e| (e.from, e.to, e.ride_min.round(), e.drive_min.round())), h.homes, h.jobs, h.retraced);
            for s in &h.suggestions {
                println!("      -> {s}");
            }
        }
    }
    // Metro.
    println!("-- metro lines ({}), trains now {}", w.subway.lines.len(), w.subway.trains.len());
    for (id, l) in &w.subway.lines {
        let n = l.stations.len();
        let gaps: Vec<f32> = l.stops.windows(2).map(|s| s[1] - s[0]).collect();
        let end_to_end = l.ride_minutes(0, n.saturating_sub(1), secs);
        let names: Vec<String> = l.stations.iter().map(|s| w.buildings.get(*s).map_or("?".into(), |b| b.name.clone())).collect();
        let (mut homes, mut jobs) = (0u32, 0u32);
        let ents: Vec<Vec2> = l.stations.iter().filter_map(|s| w.building_entrance(*s)).collect();
        for &(p, h, j) in &places {
            if ents.iter().any(|e| e.distance(p) <= 250.0) {
                homes += h;
                jobs += j;
            }
        }
        println!(
            "  {:?} {:<12} looped {} stations {} length {:.0} m | end to end {:.0} min | headway {} (peak {:?}) | riders yday {} today {} | spacing mean {:.0} | catchment(250 m) homes {} jobs {} | {:?}",
            id,
            l.name,
            l.looped,
            n,
            l.length(),
            end_to_end,
            l.headway,
            l.timetable.map(|t| t.peak(nd_sim::timetable::Kind::Metro)),
            l.riders_yesterday,
            l.riders_today,
            gaps.iter().sum::<f32>() / gaps.len().max(1) as f32,
            homes,
            jobs,
            names
        );
    }
    // Cable.
    println!("-- cable lines ({})", w.cable.lines.len());
    for (id, l) in &w.cable.lines {
        println!(
            "  {:?} {:<12} {:?} stations {} length {:.0} m cabins {} open {}..{} wait {:.1} min interval {:.1} cap/h {:.0} | riders yday {} today {} left behind yday {} sightseers yday {}",
            id,
            l.name,
            l.kind,
            l.stations.len(),
            l.length(),
            l.cabins,
            l.open,
            l.close,
            l.expected_wait(secs),
            l.interval(secs),
            l.capacity_per_hour(secs),
            l.riders_yesterday,
            l.riders_today,
            l.left_behind_yesterday,
            l.sightseers_yesterday
        );
    }
    // Rail.
    let rs = &w.rail.stats;
    println!("-- rail: stations {} trains {} riders today {} yday {} next passenger in {} timetable {:?}", rs.stations, rs.trains, rs.riders_today, rs.riders_yesterday, rs.next_passenger_in, w.rail.timetable.is_some());
    // Ferries (water lines).
    let net = w.water_net();
    println!("-- water lines ({})", net.lines.len());
    for (i, l) in net.lines.iter().enumerate() {
        println!("  #{i} {:?} from {:?} to {:?} running {} length {:.0} m", l.kind, w.buildings.get(l.from).map(|b| b.name.as_str()), l.to, l.running, nd_sim::geom::path_length(&l.path));
    }
    println!("-- trips yesterday by mode: {:?}", TripMode::ALL.iter().map(|m| (m.key(), w.vehicles.stats.trips_yesterday.get(m.index()).copied().unwrap_or(0))).collect::<Vec<_>>());
}

fn part_of(w: &World, id: CitizenId, a: &Acc) -> usize {
    let c = &w.citizens[id];
    let rode = a.boardings > 0;
    match &c.activity {
        Activity::Traveling { .. } => {
            if c.transit.is_some() {
                if rode {
                    3
                } else {
                    0
                }
            } else if rode {
                5
            } else {
                7
            }
        }
        Activity::Waiting { .. } => {
            if rode {
                4
            } else {
                1
            }
        }
        Activity::Riding { .. } | Activity::OnMetro { .. } | Activity::OnTrain { .. } | Activity::OnCable { .. } | Activity::OnFerry { .. } | Activity::Flying { .. } => 2,
        Activity::Driving { .. } | Activity::Passenger { .. } => 6,
        _ => 8,
    }
}

fn leg_name(w: &World, l: &TransitLeg) -> String {
    match l {
        TransitLeg::Bus { route, .. } => format!("bus {}", w.transit.routes.get(*route).map_or("?", |r| r.name.as_str())),
        TransitLeg::Subway { line, .. } => format!("metro {}", w.subway.lines.get(*line).map_or("?", |r| r.name.as_str())),
        TransitLeg::Cable { line, .. } => format!("cable {}", w.cable.lines.get(*line).map_or("?", |r| r.name.as_str())),
        TransitLeg::Rail { .. } => "train".into(),
        TransitLeg::Ferry { .. } => "ferry".into(),
        TransitLeg::Air { .. } => "air".into(),
        TransitLeg::Taxi => "taxi".into(),
    }
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let ticks: u64 = args.get(2).and_then(|s| s.parse().ok()).unwrap_or(0);
    let t0 = std::time::Instant::now();
    let mut w = World::read_save(&args[1]).expect("load");
    eprintln!("loaded in {:.1}s", t0.elapsed().as_secs_f32());
    inventory(&w);
    if ticks == 0 {
        return;
    }
    for k in 0..3 {
        let t = std::time::Instant::now();
        match w.suggest_bus_line(k) {
            Some(sg) => println!("-- suggested line {k}: {} to {}, {} commutes, {:.0} m, {} stops {:?} ({:.1}s)", sg.from_name, sg.to_name, sg.commutes, sg.metres, sg.stops.len(), sg.stops.iter().map(|p| (p.x as i32, p.y as i32)).collect::<Vec<_>>(), t.elapsed().as_secs_f32()),
            None => println!("-- suggested line {k}: none"),
        }
    }
    let rr = w.ridership_report(4000);
    println!("-- ridership (commutes as weighed now): commutes {} median {:.0} m | bus offered {} metro {} train {} | no bus {:?} | cheapest {:?} | when bus offered {:?} | bus {:.0} min cost {:.0}, car {:.0} min cost {:.0}, walk {:.0} min | homes near stop {}/{} jobs {}/{}", rr.commutes, rr.median_m, rr.bus_offered, rr.metro_offered, rr.train_offered, rr.no_bus, rr.cheapest, rr.cheapest_when_bus_offered, rr.bus_minutes, rr.bus_cost, rr.car_minutes, rr.car_cost, rr.walk_minutes, rr.homes_near_stop, rr.homes, rr.jobs_near_stop, rr.jobs);
    let pop0 = w.citizens.len();
    let treas0 = w.economy.treasury;
    let mut minds = RuleBasedMind::default();
    let mut live: HashMap<CitizenId, Acc> = HashMap::new();
    let mut by_mode: BTreeMap<String, Done> = BTreeMap::new();
    let mut by_line: BTreeMap<String, Done> = BTreeMap::new();
    let mut commute: Done = Done::default();
    // Bus time by line and state.
    let mut bus_state: BTreeMap<String, BTreeMap<String, u32>> = BTreeMap::new();
    // Transit trips by crow distance bin, and car / bike, to compare like with like.
    let mut bins: BTreeMap<(u32, String), Done> = BTreeMap::new();
    let started = std::time::Instant::now();
    let mut calls: BTreeMap<(String, usize), Vec<u64>> = BTreeMap::new();
    let mut gave_up_line: BTreeMap<String, u32> = BTreeMap::new();
    let mut home_late: BTreeMap<u32, (u32, u32)> = BTreeMap::new();
    let mut bikes_left: BTreeMap<String, u32> = BTreeMap::new();
    let mut medical: BTreeMap<u32, (bool, u64)> = BTreeMap::new();
    let mut call_stats: BTreeMap<String, (u32, u32, u32, u32, u32, u32)> = BTreeMap::new();
    let mut give_ups: Vec<(String, usize, u32, u64)> = Vec::new();
    let mut held_spots: HashMap<(i32, i32), (u32, BTreeMap<String, u32>)> = HashMap::new();
    // [r21-trips] taxi numbers over the run (the day's counters roll at midnight).
    let mut taxi_tot = (0u32, 0u32, 0f32, 0f32);
    let mut taxi_prev = (0u32, 0u32, 0f32, 0f32);
    let cabs0 = w.taxis.cabs.len();
    let mut taxi_req = (0u64, 0u64);
    let mut car_parts: BTreeMap<u32, (u32, f64, f64, f64, f64, f64)> = BTreeMap::new();
    let mut cab_state: BTreeMap<String, u64> = BTreeMap::new();
    for k in 0..ticks {
        w.tick(&mut minds);
        {
            let s = &w.taxis.stats;
            let now = (s.rides_today, s.gave_up_today, s.wait_minutes_today, s.fare_metres_today);
            if now.0 < taxi_prev.0 || now.1 < taxi_prev.1 {
                taxi_tot = (taxi_tot.0 + taxi_prev.0, taxi_tot.1 + taxi_prev.1, taxi_tot.2 + taxi_prev.2, taxi_tot.3 + taxi_prev.3);
            }
            taxi_prev = now;
            for r in &w.taxis.requests {
                if r.cab.is_some() { taxi_req.0 += 1 } else { taxi_req.1 += 1 }
            }
            for c in w.taxis.cabs.values() {
                *cab_state.entry(format!("{}{}/{}", if c.on_duty { "" } else { "off:" }, c.place.label(), c.job.label())).or_default() += 1;
            }
        }
        let tick = w.clock.tick;
        let hour = w.clock.minute_of_day() as u32 / 60;
        for i in w.services.active() {
            if i.kind == nd_sim::services::IncidentKind::Medical {
                medical.entry(i.id).or_insert((i.on_road, tick));
            }
        }
        for (car, (stop, t)) in &w.transit.departures {
            if *t == tick {
                if let Some(b) = w.traffic.cars.get(*car).and_then(|c| c.bus.as_ref()) {
                    let name = w.transit.routes.get(b.route).map_or("?".to_string(), |r| r.name.clone());
                    calls.entry((name.clone(), *stop)).or_default().push(tick);
                    let left = w.citizens.values().filter(|c| matches!(c.activity, Activity::Waiting { .. }) && c.transit.is_some_and(|t| matches!(t.leg, TransitLeg::Bus { route, board, .. } if route == b.route && board == *stop))).count();
                    let e = call_stats.entry(name.clone()).or_default();
                    e.0 += 1;
                    if b.retiring { e.1 += 1; }
                    if b.to_depot { e.2 += 1; }
                    if b.passengers.len() >= nd_sim::transit::BUS_CAPACITY { e.3 += 1; }
                    e.4 += left as u32;
                    if left > 0 { e.5 += 1; }
                    let bikes = w.citizens.values().filter(|c| matches!(c.activity, Activity::Waiting { .. }) && c.transit.is_some_and(|t| t.bike && matches!(t.leg, TransitLeg::Bus { route, board, .. } if route == b.route && board == *stop))).count();
                    *bikes_left.entry(name.clone()).or_default() += bikes as u32;
                }
            }
        }
        if w.clock.minute_of_day() % 60 == 0 {
            let out = w.traffic.cars.values().filter(|c| c.bus.is_some()).count() as u32;
            let home = w.traffic.cars.values().filter(|c| c.bus.as_ref().is_some_and(|b| b.to_depot || b.next_stop == usize::MAX)).count() as u32;
            home_late.insert(hour, (out, home));
        }
        // Buses.
        for car in w.traffic.cars.values() {
            let Some(b) = &car.bus else { continue };
            let name = w.transit.routes.get(b.route).map_or("?".to_string(), |r| r.name.clone());
            let st = if b.to_depot || b.next_stop == usize::MAX {
                "to_depot".to_string()
            } else if car.hold > 0.0 || car.wait == Wait::Dwell {
                "at_stop".to_string()
            } else if car.v > 1.0 {
                "moving".to_string()
            } else if car.wait == Wait::Leader {
                match car.blocked_by.and_then(|l| w.traffic.cars.get(l)) {
                    Some(l) if l.bus.is_some() && (l.hold > 0.0 || l.wait == Wait::Dwell) => "behind_bus_at_stop".to_string(),
                    Some(l) if l.bus.is_some() => "behind_bus".to_string(),
                    Some(l) => format!("behind_car_{:?}", l.wait).to_lowercase(),
                    None => "behind_unknown".to_string(),
                }
            } else {
                format!("held_{:?}", car.wait).to_lowercase()
            };
            if st != "moving" && st != "at_stop" {
                let cell = ((car.pos.x / 50.0).floor() as i32, (car.pos.y / 50.0).floor() as i32);
                let e = held_spots.entry(cell).or_default();
                e.0 += 1;
                *e.1.entry(format!("{name}:{st}")).or_default() += 1;
            }
            *bus_state.entry(name).or_default().entry(st).or_default() += 1;
        }
        // People.
        let ids: Vec<CitizenId> = w.citizens.keys().collect();
        let mut ended: Vec<(CitizenId, Acc, f32)> = Vec::new();
        for id in ids {
            let c = &w.citizens[id];
            match (c.commute.mode, live.get(&id).map(|a| a.started)) {
                (Some(m), Some(s)) if s == c.commute.started => {
                    let _ = m;
                }
                (Some(m), prev) => {
                    if prev.is_some() {
                        // A new trip began without the old one ending: drop the old.
                        live.remove(&id);
                    }
                    let purpose = match &c.activity {
                        Activity::Traveling { purpose, .. } | Activity::Driving { purpose, .. } | Activity::Passenger { purpose, .. } => Some(*purpose),
                        _ => c.transit.map(|t| t.purpose),
                    };
                    live.insert(id, Acc { started: c.commute.started, mode: Some(m), dist: c.commute.distance, purpose, ..Default::default() });
                }
                (None, Some(_)) => {
                    let a = live.remove(&id).unwrap();
                    let minutes = c.commute.last_minutes as f32;
                    if a.mode == Some(TripMode::Car) {
                        // [r21-trips] the car trip's drive, hunt and walk.
                        let bin = ((a.dist / 500.0) as u32).min(4);
                        let e = car_parts.entry(bin).or_default();
                        e.0 += 1;
                        e.1 += minutes as f64;
                        e.2 += c.commute.drive_minutes as f64;
                        e.3 += (c.commute.searched / w.config.traffic_seconds_per_tick) as f64;
                        e.4 += c.commute.walk_after as f64;
                        e.5 += c.commute.expected_drive as f64;
                    }
                    ended.push((id, a, minutes));
                    continue;
                }
                (None, None) => continue,
            }
            let part = part_of(&w, id, &live[&id]);
            let c = &w.citizens[id];
            let riding_now = matches!(c.activity, Activity::Riding { .. } | Activity::OnMetro { .. } | Activity::OnTrain { .. } | Activity::OnCable { .. } | Activity::OnFerry { .. });
            let waiting_now = matches!(c.activity, Activity::Waiting { .. });
            let leg = c.transit.map(|t| leg_name(&w, &t.leg));
            let a = live.get_mut(&id).unwrap();
            if a.purpose.is_none() {
                a.purpose = c.transit.map(|t| t.purpose);
            }
            a.parts[part] += 1;
            if part == 7 || part == 6 {
                let here = match &c.activity {
                    Activity::Driving { car, .. } => w.traffic.cars.get(*car).map_or(c.pos, |x| x.pos),
                    _ => c.pos,
                };
                if let Some(l) = a.last {
                    let d = l.distance(here);
                    a.travelled += d;
                    if d < 0.5 {
                        a.still += 1;
                    }
                }
                a.moving_ticks += 1;
                a.last = Some(here);
            } else {
                a.last = None;
            }
            if riding_now && a.was_waiting {
                a.boardings += 1;
                if a.first_line.is_none() {
                    a.first_line = leg.clone();
                }
            }
            if a.was_waiting && !waiting_now && !riding_now {
                a.gave_up = true;
                *gave_up_line.entry(a.wait_line.clone().unwrap_or_default()).or_default() += 1;
                if let Some((l, st)) = a.wait_stop.clone() {
                    give_ups.push((l, st, hour, tick.saturating_sub(a.wait_since)));
                }
            }
            if waiting_now {
                if !a.was_waiting {
                    a.wait_since = tick;
                }
                a.wait_line = leg.clone();
                a.wait_stop = c.transit.and_then(|t| match t.leg {
                    TransitLeg::Bus { route, board, .. } => Some((w.transit.routes.get(route).map_or("?".to_string(), |r| r.name.clone()), board)),
                    _ => None,
                });
            }
            a.was_waiting = waiting_now;
            if a.first_line.is_none() && riding_now {
                // Boarded without a wait tick (bus there on arrival).
                a.boardings += 1;
                a.first_line = leg;
            }
        }
        for (_, a, minutes) in ended {
            let Some(m) = a.mode else { continue };
            let key = m.key().to_string();
            by_mode.entry(key.clone()).or_default().add(&a, minutes);
            if let Some(l) = &a.first_line {
                by_line.entry(l.clone()).or_default().add(&a, minutes);
            }
            if matches!(a.purpose, Some(Purpose::Work)) {
                commute.add(&a, minutes);
            }
            let bin = ((a.dist / 500.0) as u32).min(8);
            bins.entry((bin, key)).or_default().add(&a, minutes);
        }
        if k % 240 == 239 {
            eprintln!("  tick {} of {ticks} ({:.0}s) day {} {:02}:{:02}", k + 1, started.elapsed().as_secs_f32(), w.clock.day(), w.clock.minute_of_day() / 60, w.clock.minute_of_day() % 60);
        }
    }
    println!("== after {ticks} ticks ({:.0}s): population {} -> {} treasury {:.0} -> {:.0} ({:+.0})", started.elapsed().as_secs_f32(), pop0, w.citizens.len(), treas0, w.economy.treasury, w.economy.treasury - treas0);
    {
        let l = &w.economy.ledger;
        let v: Vec<String> = nd_sim::economy::Flow::ALL.iter().enumerate().filter(|(i, _)| l.yesterday[*i].abs() > 1.0).map(|(i, f)| format!("{:?} {:.0}", f, l.yesterday[i])).collect();
        println!("-- ledger yesterday: {}", v.join(", "));
        let mut items: Vec<String> = l.items_yesterday.iter().filter(|e| e.amount.abs() > 500.0).map(|e| format!("{:?}/{:?} {:.0} x{}", e.flow, e.item, e.amount, e.count)).collect();
        items.sort();
        println!("-- ledger items yesterday: {}", items.join(" | "));
    }
    {
        let t = (taxi_tot.0 + taxi_prev.0, taxi_tot.1 + taxi_prev.1, taxi_tot.2 + taxi_prev.2, taxi_tot.3 + taxi_prev.3);
        let on_duty = w.taxis.cabs.values().filter(|c| c.on_duty).count();
        println!("-- taxis over the run: rides {} gave up {} (success {:.0}%), mean wait of riders who got a cab {:.1} min, mean fare ride {:.0} m | cabs {} -> {} (on duty now {}), companies {}, waiting now {}", t.0, t.1, 100.0 * t.0 as f32 / (t.0 + t.1).max(1) as f32, t.2 / t.0.max(1) as f32, t.3 / t.0.max(1) as f32, cabs0, w.taxis.cabs.len(), on_duty, w.taxi_companies().len(), w.taxis.requests.len());
        println!("   request-ticks with a cab sent {} / with none {}; cab-ticks by state {:?}", taxi_req.0, taxi_req.1, cab_state);
    }
    println!("-- drive overhead (reckoned over free flow) {:.1} min over {} drives", w.vehicles.stats.drive_overhead, w.vehicles.stats.drive_overhead_n);
    for (b, e) in &car_parts {
        let n = e.0.max(1) as f64;
        println!("-- car trips {}-{} m: n {} door to door {:.0} min, drive {:.0} (of it hunting {:.0}), walk from the car {:.0} m, expected drive {:.0}", b * 500, b * 500 + 500, e.0, e.1 / n, e.2 / n, e.3 / n, e.4 / n, e.5 / n);
    }
    println!("-- trips finished, by first mode chosen (minutes per part are means per trip):");
    for (k, d) in by_mode.iter_mut() {
        d.line(k);
    }
    println!("-- commutes (purpose work):");
    commute.line("work");
    println!("-- transit trips by first line boarded:");
    for (k, d) in by_line.iter_mut() {
        d.line(k);
    }
    println!("-- by crow distance (500 m bins), mode:");
    for ((bin, m), d) in bins.iter_mut() {
        if d.n >= 5 {
            d.line(&format!("{}-{} m {m}", bin * 500, bin * 500 + 500));
        }
    }
    println!("-- bus time by line (bus-ticks):");
    for (l, m) in &bus_state {
        let total: u32 = m.values().sum();
        let mut v: Vec<(&String, &u32)> = m.iter().collect();
        v.sort_by(|a, b| b.1.cmp(a.1));
        println!("  {l:<14} {total:6} | {}", v.iter().map(|(k, n)| format!("{k} {:.0}%", 100.0 * **n as f32 / total as f32)).collect::<Vec<_>>().join(", "));
    }
    println!("-- gave up waiting, by line: {gave_up_line:?}");
    {
        let day2 = (w.clock.tick / 1440 - 1) * 1440;
        let road = medical.values().filter(|(r, t)| *r && *t >= day2).count();
        let ill = medical.values().filter(|(r, t)| !*r && *t >= day2).count();
        println!("-- medical incidents on the last day: crash injuries {road}, taken ill {ill} (whole run: {})", medical.len());
    }
    println!("-- of those left waiting, with bikes: {bikes_left:?}");
    println!("-- calls (n, retiring, to_depot, full, riders left waiting after the call, calls leaving someone): {call_stats:?}");
    println!("-- buses out / going home by hour: {home_late:?}");
    for (id, c) in &w.traffic.cars {
        if let Some(b) = c.bus.as_ref().filter(|b| b.to_depot || b.next_stop == usize::MAX) {
            let lane = c.route.get(c.idx).copied();
            println!("  homeward bus {:?} line {:?} at ({:.0},{:.0}) v {:.1} wait {:?} idx {}/{} s {:.0}/{:.0} lane {:?} depot {:?} blocked_by {:?}", id, w.transit.routes.get(b.route).map(|r| r.name.as_str()), c.pos.x, c.pos.y, c.v, c.wait, c.idx, c.route.len(), c.s, c.s_end, lane, b.depot, c.blocked_by);
        }
    }
    let mut gh: BTreeMap<String, BTreeMap<u32, (u32, u64)>> = BTreeMap::new();
    for (l, _st, h, waited) in &give_ups {
        let e = gh.entry(l.clone()).or_default().entry(*h).or_default();
        e.0 += 1;
        e.1 += waited;
    }
    for (l, m) in &gh {
        println!("  bus gave up {l}: by hour (n, mean wait) {:?}", m.iter().map(|(h, (n, wt))| (*h, *n, wt / (*n as u64).max(1))).collect::<Vec<_>>());
    }
    let mut gs: BTreeMap<(String, usize), u32> = BTreeMap::new();
    for (l, st, _, _) in &give_ups {
        *gs.entry((l.clone(), *st)).or_default() += 1;
    }
    let mut gsv: Vec<_> = gs.into_iter().collect();
    gsv.sort_by(|a, b| b.1.cmp(&a.1));
    for ((l, st), n) in gsv.iter().take(12) {
        let ncalls = calls.get(&(l.clone(), *st)).map_or(0, |v| v.len());
        let pos = w.transit.routes.values().find(|r| &r.name == l).and_then(|r| r.stops.get(*st)).map(|s| (s.pos.x as i32, s.pos.y as i32));
        println!("  gave up at {l} stop {st} {pos:?}: {n} (bus calls there in the run: {ncalls})");
    }
    let mut hs: Vec<_> = held_spots.into_iter().collect();
    hs.sort_by(|a, b| b.1 .0.cmp(&a.1 .0));
    println!("-- where buses stand (not at a stop), bus-ticks per 50 m cell:");
    for ((x, y), (n, m)) in hs.iter().take(15) {
        let mut v: Vec<_> = m.iter().collect();
        v.sort_by(|a, b| b.1.cmp(a.1));
        println!("  ({}, {}) {n}: {:?}", x * 50 + 25, y * 50 + 25, v.iter().take(4).collect::<Vec<_>>());
    }
    println!("-- calls: gaps between buses at each stop, 07:00-20:00 (mean gap; a rider turning up at random waits E[g^2]/2E[g]):");
    let mut per_line: BTreeMap<String, (f64, f64, u32)> = BTreeMap::new();
    let day0 = (w.clock.tick / 1440) * 1440;
    for ((line, _stop), ts) in &calls {
        let ts: Vec<u64> = ts.iter().copied().filter(|t| *t >= day0.saturating_sub(1440) + 7 * 60 && *t < day0.saturating_sub(1440) + 20 * 60).collect();
        for g in ts.windows(2).map(|w| (w[1] - w[0]) as f64) {
            let e = per_line.entry(line.clone()).or_default();
            e.0 += g;
            e.1 += g * g;
            e.2 += 1;
        }
    }
    for (line, (s1, s2, n)) in &per_line {
        println!("  {line:<14} gaps {n} mean gap {:.1} min, random-arrival wait {:.1} min", s1 / *n as f64, s2 / (2.0 * s1));
    }
    inventory(&w);
    let rr = w.ridership_report(4000);
    println!("-- ridership after: bus offered {} | cheapest {:?} | when bus offered {:?} | bus {:.0} min, car {:.0} min", rr.bus_offered, rr.cheapest, rr.cheapest_when_bus_offered, rr.bus_minutes, rr.car_minutes);
}
