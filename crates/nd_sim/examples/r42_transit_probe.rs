//! [r42-transit] The transit table of a save over `hours`: mode split and
//! minutes by mode, each bus line's speed and where its buses' time goes,
//! riders per vehicle by hour (buses, metro, ferries), and how cars fare.
//!
//! `lanes` after the hours marks bus lanes on every bus line's streets first,
//! `riders` has every bus and metro line follow its riders.
//!
//! cargo run --profile fast -p nd_sim --features probes --example r42_transit_probe -- save.ron [hours]

use nd_sim::citizens::TripMode;
use nd_sim::World;
use std::collections::BTreeMap;

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let src = args.get(1).cloned().expect("save path");
    let hours: u64 = args.get(2).and_then(|s| s.parse().ok()).unwrap_or(48);
    let mut w = World::read_save(&src).expect("load");
    let mut minds = nd_minds::RuleBasedMind::default();
    let secs = w.config.traffic_seconds_per_tick;
    if args.iter().any(|a| a == "lanes") {
        w.economy.treasury += 10_000_000.0;
        for r in w.transit.routes.keys().collect::<Vec<_>>() {
            let done = w.set_line_bus_lanes(r, true);
            println!("   {}: {done:?}", w.transit.routes[r].name);
        }
    }
    if args.iter().any(|a| a == "riders") {
        for l in w.timetabled_lines() {
            let _ = w.set_line_preset(l, nd_sim::timetable::Preset::Riders);
        }
    }
    let start = w.clock.tick;
    println!("== {src}: day {} {:02}:{:02}, people {}, {} s of traffic a tick", w.clock.day(), w.clock.hour(), w.clock.minute_of_day() % 60, w.citizens.len(), secs);
    println!("   bus lines {}, metro lines {}, ferry docks {}", w.transit.routes.len(), w.subway.lines.len(), w.ports.ports.values().filter(|p| p.kind.is_ferry()).count());
    // Bus: metres driven and ticks by what held the bus, per line.
    let mut metres: BTreeMap<String, f64> = BTreeMap::new();
    let mut held: BTreeMap<String, BTreeMap<String, u64>> = BTreeMap::new();
    let (mut car_m, mut car_t, mut car_still) = (0f64, 0u64, 0u64);
    // Riders and vehicles by hour.
    let mut bus_h = [[0u64; 2]; 24];
    let mut metro_h = [[0u64; 3]; 24];
    let mut ferry_h = [[0u64; 2]; 24];
    let mut metro_max = 0usize;
    // Standing buses: on which lane, and who stands ahead (`diag`).
    let diag = args.iter().any(|a| a == "diag");
    let mut stood: BTreeMap<String, u64> = BTreeMap::new();
    let mut in_lane: BTreeMap<String, u64> = BTreeMap::new();
    let mut trips = [0u64; 16];
    let mut last = w.vehicles.stats.trips_today;
    let mut sailings: BTreeMap<String, u32> = BTreeMap::new();
    let mut left_on_pier = 0u64;
    while w.clock.tick < start + hours * 60 {
        w.tick(&mut minds);
        w.drain_events();
        let now = w.vehicles.stats.trips_today;
        for i in 0..now.len().min(16) {
            trips[i] += if now[i] >= last[i] { now[i] - last[i] } else { now[i] } as u64;
        }
        last = now;
        let h = w.clock.hour() as usize % 24;
        for c in w.traffic.cars.values() {
            let d = c.pos.distance(c.prev_pos) as f64;
            if d > 200.0 {
                continue;
            }
            if let Some(b) = &c.bus {
                let name = w.transit.routes.get(b.route).map_or("gone".to_string(), |r| r.name.clone());
                bus_h[h][0] += b.passengers.len() as u64;
                bus_h[h][1] += (!b.to_depot) as u64;
                let what = if b.to_depot { "going home".to_string() } else if c.hold > 0.0 { "at a stop".into() } else { format!("{:?}", c.wait) };
                if !b.to_depot {
                    *metres.entry(name.clone()).or_default() += d;
                }
                *held.entry(name).or_default().entry(what).or_default() += 1;
            } else if c.owned.is_some() && c.hold <= 0.0 {
                car_m += d;
                car_t += 1;
                car_still += (d < 1.0) as u64;
            }
        }
        if diag && w.clock.tick % 5 == 0 {
            let net = &w.traffic.net;
            let role = |c: &nd_sim::Car| if c.bus.is_some() { "bus" } else if c.heavy() { "lorry" } else if c.owned.is_some() { "car" } else { "other" };
            let next = |c: &nd_sim::Car| {
                let l = &net.lanes[c.route[c.idx] as usize];
                match c.route.get(c.idx + 1) {
                    None => "stops here".to_string(),
                    Some(&n) if l.is_beside(n) => "changes lane".into(),
                    Some(&n) => ["left", "straight", "right"][(net.lanes[n as usize].turn + 1) as usize].into(),
                }
            };
            for c in w.traffic.cars.values() {
                let lane = &net.lanes[c.route[c.idx] as usize];
                if lane.bus {
                    // Going straight on: could it have from the lane beside,
                    // and how long is this piece?
                    let why = if c.bus.is_none() && next(c) == "straight" {
                        let beside = lane.left.map(|l| &net.lanes[l as usize]);
                        let could = beside.is_some_and(|b| b.next.iter().any(|&n| net.lanes[n as usize].turn == 0 && net.lanes[n as usize].permitted));
                        format!(", lane beside {} straight on, piece {} m, came in by {}", if could { "goes" } else { "does not go" }, if lane.length < 40.0 { "under 40" } else if lane.length < 90.0 { "40 to 90" } else { "over 90" }, if c.idx == 0 { "starting here" } else if net.lanes[c.route[c.idx - 1] as usize].is_connector() { ["a left turn", "straight on", "a right turn"][(net.lanes[c.route[c.idx - 1] as usize].turn + 1) as usize] } else { "a lane change" })
                    } else { String::new() };
                    *in_lane.entry(format!("{} going {}{}{why}", role(c), next(c), if c.entering { " (at the curb)" } else { "" })).or_default() += 1;
                }
                if !c.bus.as_ref().is_some_and(|b| !b.to_depot) || c.hold > 0.0 || c.v > 1.0 {
                    continue;
                }
                let on = if lane.is_connector() { "junction" } else if lane.bus { "bus lane" } else if lane.left.is_some() || lane.right.is_some() { "wide street" } else { "one-lane street" };
                // The head of the queue it stands in, along its own lane.
                let mut head = c;
                for _ in 0..40 {
                    let Some(n) = head.blocked_by.and_then(|b| w.traffic.cars.get(b)) else { break };
                    if n.route[n.idx] != head.route[head.idx] {
                        break;
                    }
                    head = n;
                }
                let who = if std::ptr::eq(head, c) { "itself".to_string() } else { format!("{} going {}", role(head), next(head)) };
                *stood.entry(format!("{on}: head of queue {who}, {:?}", head.wait)).or_default() += 1;
            }
        }
        for t in w.subway.trains.values() {
            let n = t.run.passengers.len();
            metro_max = metro_max.max(n);
            metro_h[h][0] += n as u64;
            metro_h[h][1] += 1;
            metro_h[h][2] += (n == 0) as u64;
        }
        for s in w.ports.ships.values().filter(|s| s.kind.is_ferry() && !s.home) {
            ferry_h[h][0] += s.passengers as u64;
            ferry_h[h][1] += 1;
        }
        if w.clock.minute_of_day() == 1439 {
            for p in w.ports.ports.values().filter(|p| p.kind.is_ferry()) {
                let Some(b) = p.building else { continue };
                let n = w.buildings.get(b).map_or(String::new(), |x| x.name.clone());
                let (on, wait, _, runs) = p.timeline.totals(false);
                println!("   day {} ferry {n}: {runs} sailings ({} extra), boarded {on}, mean wait {:?}", w.clock.day(), p.extra_today, wait);
                *sailings.entry(n).or_default() += runs;
            }
            for r in w.transit.routes.values() {
                let (on, wait, miss, _) = r.timeline.totals(false);
                println!("   day {} bus {}: boarded {on}, mean wait {:?} min, gave up {miss}, loop {:.0} min, buses {}, headway {}", w.clock.day(), r.name, wait, r.loop_minutes(secs), r.buses, r.headway(secs));
            }
            for l in w.subway.lines.values() {
                let (on, wait, _, runs) = l.timeline.totals(false);
                println!("   day {} metro {}: boarded {on}, mean wait {:?} min, runs {runs}, headway {}, {:.1} km, {} stations", w.clock.day(), l.name, wait, l.headway, l.length() / 1000.0, l.stations.len());
            }
        }
        if w.clock.tick % 60 == 0 {
            left_on_pier += w.ports.boarding.values().map(|n| *n as u64).sum::<u64>();
        }
    }
    let all: u64 = trips.iter().sum();
    let split: Vec<String> = TripMode::ALL.iter().filter(|m| trips[m.index()] > 0).map(|m| format!("{} {:.1}%", m.key(), trips[m.index()] as f64 * 100.0 / all.max(1) as f64)).collect();
    println!("trips begun {all}: {}", split.join(", "));
    // Done trips by mode set: minutes door to door and crow-flight metres.
    let mut by: BTreeMap<&'static str, (Vec<u16>, f64)> = BTreeMap::new();
    for (id, _) in &w.citizens {
        for t in w.travel.trips(id).filter(|t| t.done && t.depart >= start && t.events & nd_sim::travel_log::ev::CUT == 0) {
            let keys = t.mode_keys();
            let Some(k) = ["bus", "subway", "metro", "ferry", "train", "car", "taxi", "bike", "walk"].into_iter().find(|k| keys.contains(k)) else { continue };
            let (Some(a), Some(b)) = (t.from.and_then(|b| w.building_entrance(b)), t.to.and_then(|b| w.building_entrance(b))) else { continue };
            let e = by.entry(k).or_default();
            e.0.push(t.minutes);
            e.1 += a.distance(b) as f64;
        }
    }
    // Fresh trips by mode: the minutes expected when choosing, and taken.
    let mut told: BTreeMap<&'static str, Vec<(f32, f32)>> = BTreeMap::new();
    for (id, _) in &w.citizens {
        let Some(p) = w.insight.people.get(id) else { continue };
        for r in p.trips.records() {
            let nd_sim::insight::Ev::Trip { mode, minutes, leg: false, .. } = r.ev else { continue };
            let Some(t) = w.travel.trips(id).find(|t| t.done && t.depart == r.tick && t.depart >= start && t.events & nd_sim::travel_log::ev::CUT == 0) else { continue };
            if minutes > 0.0 {
                told.entry(nd_sim::insight::mode_key(mode)).or_default().push((minutes, t.minutes as f32));
            }
        }
    }
    for (k, v) in &told {
        let mid = |mut x: Vec<f32>| { x.sort_by(f32::total_cmp); x[x.len() / 2] };
        println!("   {k}: {} trips expected {:.0} min and took {:.0} (medians), took over expected {:.2}", v.len(), mid(v.iter().map(|x| x.0).collect()), mid(v.iter().map(|x| x.1).collect()), mid(v.iter().map(|x| x.1 / x.0).collect()));
    }
    for (k, (mut v, m)) in by {
        v.sort_unstable();
        let n = v.len();
        println!("   {k}: {n} trips, median {} min, p90 {} min, mean {:.0} m", v[n / 2], v[n * 9 / 10], m / n as f64);
    }
    println!("cars (private): mean speed {:.1} km/h, standing {:.1}%", car_m / (car_t.max(1) as f64 * secs as f64) * 3.6, car_still as f64 * 100.0 / car_t.max(1) as f64);
    for (n, h) in &held {
        let on: u64 = h.iter().filter(|(k, _)| *k != "going home").map(|x| *x.1).sum();
        let parts: Vec<String> = h.iter().map(|(k, v)| format!("{k} {:.0}%", *v as f64 * 100.0 / h.values().sum::<u64>().max(1) as f64)).collect();
        println!("bus {n}: {:.1} km/h, {:.1} km driven | {}", metres.get(n).unwrap_or(&0.0) / (on.max(1) as f64 * secs as f64) * 3.6, metres.get(n).unwrap_or(&0.0) / 1000.0, parts.join(", "));
    }
    for (what, m) in [("standing buses", &stood), ("vehicles in bus lanes", &in_lane)] {
        let all: u64 = m.values().sum();
        let mut v: Vec<_> = m.iter().collect();
        v.sort_by(|a, b| b.1.cmp(a.1));
        for (k, n) in v.into_iter().take(16) {
            println!("   {what} {:.1}%: {k}", *n as f64 * 100.0 / all as f64);
        }
    }
    println!("hour: riders per bus (buses) | per metro train (trains, empty%) | per ferry");
    let days = hours as f64 / 24.0;
    for h in 0..24 {
        let r = |x: u64, n: u64| x as f64 / n.max(1) as f64;
        println!("  {h:02}: {:5.1} ({:4.1}) | {:5.1} ({:4.1}, {:3.0}%) | {:5.1}", r(bus_h[h][0], bus_h[h][1]), bus_h[h][1] as f64 / 60.0 / days, r(metro_h[h][0], metro_h[h][1]), metro_h[h][1] as f64 / 60.0 / days, r(metro_h[h][2], metro_h[h][1]) * 100.0, r(ferry_h[h][0], ferry_h[h][1]));
    }
    println!("fullest metro train {metro_max} of {}; people on piers on the hour, summed {left_on_pier}", nd_sim::subway::CAPACITY);
    for (_, r) in &w.transit.routes {
        println!("line {} {} stops two-way {} fare {}: problems {:?}", r.name, r.stops.len(), r.two_way, r.fare, r.route_problems().iter().map(|p| p.to_string()).collect::<Vec<_>>());
    }
    println!("ridership {}", format!("{:?}", w.ridership_report(100_000)));
    println!("after: people {}, treasury {:.0}", w.citizens.len(), w.economy.treasury);
}
