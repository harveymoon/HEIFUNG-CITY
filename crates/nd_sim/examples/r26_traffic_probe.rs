//! [r26-traffic] Traffic truth on a save, over `hours` (default 48): trips
//! by mode, the car owners' share driving, trip length by mode (crow km and
//! clock minutes, median and p90, from the travel log), parking search per
//! car trip and where the cars parked, car park occupancy, private cars on
//! the road at the evening peak and their speeds, what the mode choice
//! expects a car trip to take against the bike and the walk (a sample of
//! car owners, home to work and back), people, treasury and tick time.
//!
//! cargo run --profile fast -p nd_sim --example r26_traffic_probe -- save.ron [hours]

use nd_sim::citizens::{Purpose, TripMode};
use nd_sim::travel_log::mode_bit;
use nd_sim::world::TripQuery;
use nd_sim::World;
use std::collections::{HashMap, HashSet};
use std::time::Instant;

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

fn q(v: &mut [f32], f: f32) -> f32 {
    if v.is_empty() {
        return 0.0;
    }
    v.sort_by(|a, b| a.total_cmp(b));
    v[((v.len() as f32 - 1.0) * f).round() as usize]
}

/// The main mode of a logged trip (its bits): the car over a cab over
/// transit over the bike over the walk.
fn main_mode(bits: u16) -> Option<TripMode> {
    let lift = bits & nd_sim::travel_log::MODE_LIFT != 0;
    for m in [TripMode::Car, TripMode::Taxi, TripMode::Subway, TripMode::Train, TripMode::Bus, TripMode::Ferry, TripMode::Cable, TripMode::Bike, TripMode::Walk] {
        if bits & mode_bit(m) != 0 {
            let _ = lift;
            return Some(m);
        }
    }
    None
}

fn parks(w: &World) -> (u32, u32) {
    let (mut used, mut cap) = (0u32, 0u32);
    for b in w.buildings.values() {
        if b.is_parking() && b.parking_capacity > 0 {
            cap += b.parking_capacity as u32;
            used += (b.parking_capacity - b.parking_free()) as u32;
        }
    }
    (used, cap)
}

/// What the mode choice expects of a car owner's commute (from where they
/// are, home or work, to the other), without the day's whim.
fn planner(w: &World) -> String {
    let mut car = Vec::new();
    let mut bike = Vec::new();
    let mut walk = Vec::new();
    let (mut n, mut car_first, mut had_car) = (0u32, 0u32, 0u32);
    let mut ids: Vec<_> = w.citizens.iter().filter(|(_, c)| c.owns_car && c.inside.is_some() && c.work.is_some() && c.home.is_some()).map(|(id, _)| id).collect();
    ids.truncate(400);
    for id in ids {
        let c = &w.citizens[id];
        let (Some(home), Some(work), Some(inside)) = (c.home, c.work, c.inside) else { continue };
        let (target, purpose) = if inside == home { (work, Purpose::Work) } else { (home, Purpose::Home) };
        let (Some(from), Some(to)) = (w.building_entrance(inside), w.building_entrance(target)) else { continue };
        if from.distance(to) < 300.0 {
            continue;
        }
        let qy = TripQuery { from, to, target, purpose, allow_transit: true, allow_car: true, allow_bike: true };
        let opts = w.mode_options(id, &qy);
        n += 1;
        let best = opts.iter().min_by(|a, b| a.cost.total_cmp(&b.cost)).map(|o| o.mode);
        if let Some(o) = opts.iter().filter(|o| o.mode == TripMode::Car).min_by(|a, b| a.cost.total_cmp(&b.cost)) {
            had_car += 1;
            car.push(o.minutes);
        }
        if best == Some(TripMode::Car) {
            car_first += 1;
        }
        if let Some(o) = opts.iter().find(|o| o.mode == TripMode::Bike) {
            bike.push(o.minutes);
        }
        if let Some(o) = opts.iter().find(|o| o.mode == TripMode::Walk) {
            walk.push(o.minutes);
        }
    }
    format!(
        "planner sample {n} owners (commute over 300 m): car offered {had_car}, car best {car_first} | expected clock min car p50 {:.0} p90 {:.0} | bike p50 {:.0} | walk p50 {:.0}",
        q(&mut car, 0.5),
        q(&mut car, 0.9),
        q(&mut bike, 0.5),
        q(&mut walk, 0.5)
    )
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let src = args.get(1).cloned().expect("save path");
    let hours: u64 = args.get(2).and_then(|s| s.parse().ok()).unwrap_or(48);
    let t0 = Instant::now();
    let mut w = World::read_save(&src).expect("load");
    println!("loaded {src} in {:.1}s: day {} {:02}:{:02} people {} treasury {:.0}", t0.elapsed().as_secs_f32(), w.clock.day(), w.clock.hour(), w.clock.minute_of_day() % 60, w.citizens.len(), w.economy.treasury);
    let (pop0, cash0) = (w.citizens.len(), w.economy.treasury);
    let mut minds = nd_minds::RuleBasedMind::default();
    let start = w.clock.tick;
    let end = start + hours * 60;
    let mut total = [0u32; 16];
    let mut last = w.vehicles.stats.trips_today;
    let (mut search, mut last_search) = (0.0f64, w.vehicles.stats.search_seconds_today);
    let (mut parked, mut last_parked) = ([0u32; 4], w.vehicles.stats.parked_today);
    let (mut circled, mut last_circled) = (0u32, w.vehicles.stats.circled_today);
    // [r26-traffic] drives timed against their ETA (n, eta min, drove min), long walks with no other way, outings given up
    let mut eta = (0u32, 0.0f64, 0.0f64);
    let mut last_eta = (w.vehicles.stats.eta_drives_today, w.vehicles.stats.eta_minutes_today, w.vehicles.stats.eta_drove_today);
    let (mut noway, mut last_noway) = ((0u32, 0u32), (w.vehicles.stats.walked_no_other_way_today, w.vehicles.stats.stayed_no_way_today));
    let mut tick_ms: Vec<f32> = Vec::new();
    let mut peak_cars = 0usize;
    let (mut speed_sum, mut speed_n, mut slow_n) = (0.0f64, 0u64, 0u64);
    let (mut peak_speed_sum, mut peak_speed_n) = (0.0f64, 0u64);
    let mut occ: Vec<String> = Vec::new();
    // Private drives (Trip/ToLot) sampled every 10th tick: why the stopped ones stand.
    let mut waits: HashMap<String, u64> = HashMap::new();
    let (mut drive_samples, mut stopped_samples) = (0u64, 0u64);
    let mut seen: HashSet<(nd_sim::citizens::CitizenId, u64)> = HashSet::new();
    // mode -> (crow metres, clock minutes)
    let mut trips: HashMap<TripMode, Vec<(f32, f32)>> = HashMap::new();
    let (mut owner_trips, mut owner_car) = (0u32, 0u32);
    let collect = |w: &World, seen: &mut HashSet<_>, trips: &mut HashMap<TripMode, Vec<(f32, f32)>>, owner_trips: &mut u32, owner_car: &mut u32| {
        for (id, c) in w.citizens.iter() {
            for t in w.travel.trips(id) {
                if t.depart < start || !t.done || !seen.insert((id, t.depart)) {
                    continue;
                }
                if t.events & nd_sim::travel_log::ev::CUT != 0 {
                    continue;
                }
                let Some(m) = main_mode(t.modes) else { continue };
                let d = match (t.from.and_then(|b| w.building_entrance(b)), t.to.and_then(|b| w.building_entrance(b))) {
                    (Some(a), Some(b)) => a.distance(b),
                    _ => continue,
                };
                trips.entry(m).or_default().push((d, t.minutes as f32));
                if c.owns_car {
                    *owner_trips += 1;
                    if m == TripMode::Car && t.modes & nd_sim::travel_log::MODE_LIFT == 0 {
                        *owner_car += 1;
                    }
                }
            }
        }
    };
    println!("  at load: {}", planner(&w));
    while w.clock.tick < end {
        let t = Instant::now();
        w.tick(&mut minds);
        tick_ms.push(t.elapsed().as_secs_f32() * 1000.0);
        w.drain_events();
        let st = &w.vehicles.stats;
        let now = st.trips_today;
        for i in 0..now.len().min(16) {
            let d = if now[i] >= last[i] { now[i] - last[i] } else { now[i] };
            total[i] += d;
        }
        last = now;
        let s = st.search_seconds_today;
        search += if s >= last_search { s - last_search } else { s } as f64;
        last_search = s;
        for k in 0..4 {
            let p = st.parked_today[k];
            parked[k] += if p >= last_parked[k] { p - last_parked[k] } else { p };
        }
        last_parked = st.parked_today;
        let e = (st.eta_drives_today, st.eta_minutes_today, st.eta_drove_today);
        if e.0 >= last_eta.0 {
            eta.0 += e.0 - last_eta.0;
            eta.1 += (e.1 - last_eta.1) as f64;
            eta.2 += (e.2 - last_eta.2) as f64;
        } else {
            eta.0 += e.0;
            eta.1 += e.1 as f64;
            eta.2 += e.2 as f64;
        }
        last_eta = e;
        let nw = (st.walked_no_other_way_today, st.stayed_no_way_today);
        noway.0 += if nw.0 >= last_noway.0 { nw.0 - last_noway.0 } else { nw.0 };
        noway.1 += if nw.1 >= last_noway.1 { nw.1 - last_noway.1 } else { nw.1 };
        last_noway = nw;
        let cc = st.circled_today;
        circled += if cc >= last_circled { cc - last_circled } else { cc };
        last_circled = cc;
        let hour = w.clock.hour();
        let mut on_road = 0usize;
        for c in w.traffic.cars.values() {
            if c.owned.is_none() || c.entering {
                continue;
            }
            on_road += 1;
            speed_sum += c.v as f64;
            speed_n += 1;
            if c.v < 2.0 {
                slow_n += 1;
            }
            if (16..19).contains(&hour) {
                peak_speed_sum += c.v as f64;
                peak_speed_n += 1;
            }
        }
        if (16..19).contains(&hour) {
            peak_cars = peak_cars.max(on_road);
        }
        let mod_ = w.clock.minute_of_day();
        if mod_ == 12 * 60 || mod_ == 18 * 60 {
            let (u, c) = parks(&w);
            occ.push(format!("d{} {:02}h {u}/{c} ({:.0}%)", w.clock.day(), hour, u as f32 * 100.0 / c.max(1) as f32));
        }
        if w.clock.tick % 10 == 0 {
            for c in w.traffic.cars.values() {
                if c.owned.is_none() || !matches!(c.errand, nd_sim::vehicle::Errand::Trip | nd_sim::vehicle::Errand::ToLot(_)) {
                    continue;
                }
                drive_samples += 1;
                if c.v < 1.0 {
                    stopped_samples += 1;
                    let k = if c.entering { "entering".to_string() } else if c.hold > 0.0 { format!("hold/{:?}", c.wait) } else { format!("{:?}", c.wait) };
                    *waits.entry(k).or_default() += 1;
                }
            }
        }
        if mod_ == 17 * 60 + 30 {
            // Where the private cars on the road stand: by errand, slow or
            // not, and the 100 m cells with the most standing.
            let mut by: HashMap<String, (u32, u32)> = HashMap::new();
            let mut cells: HashMap<(i32, i32), u32> = HashMap::new();
            let mut age: Vec<f32> = Vec::new();
            for c in w.traffic.cars.values() {
                if c.owned.is_none() {
                    continue;
                }
                let k = format!("{:?}", c.errand);
                let k = k.split(|ch: char| ch == '(' || ch == ' ').next().unwrap_or("").to_string();
                let e = by.entry(k).or_default();
                e.0 += 1;
                if c.v < 2.0 {
                    e.1 += 1;
                    *cells.entry(((c.pos.x / 100.0).floor() as i32, (c.pos.y / 100.0).floor() as i32)).or_default() += 1;
                }
                age.push(c.age);
            }
            let mut by: Vec<_> = by.into_iter().collect();
            by.sort();
            let mut cells: Vec<_> = cells.into_iter().collect();
            cells.sort_by(|a, b| b.1.cmp(&a.1));
            cells.truncate(6);
            let cells: Vec<String> = cells.iter().map(|((x, y), n)| format!("({},{}) {n}", x * 100 + 50, y * 100 + 50)).collect();
            println!("  d{} 17:30 private cars by errand (all, slow): {:?} | slowest cells: {} | on the road for (s) p50 {:.0} p90 {:.0}", w.clock.day(), by, cells.join(" "), q(&mut age.clone(), 0.5), q(&mut age, 0.9));
        }
        if mod_ == 8 * 60 || mod_ == 18 * 60 {
            println!("  d{} {:02}h: {} | private cars on the road {on_road}", w.clock.day(), hour, planner(&w));
        }
        if (w.clock.tick - start) % 360 == 0 {
            collect(&w, &mut seen, &mut trips, &mut owner_trips, &mut owner_car);
        }
    }
    collect(&w, &mut seen, &mut trips, &mut owner_trips, &mut owner_car);
    let car_trips = total[TripMode::Car.index()].max(1);
    println!("=== over {hours} h ===");
    println!("trips begun: {}", share(&total));
    println!("car owners' finished trips {owner_trips}, driven {owner_car} ({:.1}%)", owner_car as f32 * 100.0 / owner_trips.max(1) as f32);
    println!("trip length by main mode (crow km | clock min | real min at 4 s a tick):");
    for m in MODES {
        let Some(v) = trips.get(&m) else { continue };
        let mut km: Vec<f32> = v.iter().map(|x| x.0 / 1000.0).collect();
        let mut mi: Vec<f32> = v.iter().map(|x| x.1).collect();
        let (k5, k9, m5, m9) = (q(&mut km, 0.5), q(&mut km, 0.9), q(&mut mi, 0.5), q(&mut mi, 0.9));
        let over1h = v.iter().filter(|x| x.1 > 900.0).count();
        println!("  {:?}: n {} km p50 {k5:.2} p90 {k9:.2} | min p50 {m5:.0} p90 {m9:.0} | real p50 {:.1} p90 {:.1} | over an hour real {over1h}", m, v.len(), m5 * 4.0 / 60.0, m9 * 4.0 / 60.0);
    }
    let walks = trips.get(&TripMode::Walk).cloned().unwrap_or_default();
    let long_walks = walks.iter().filter(|x| x.0 > 1500.0).count();
    let longer_walks = walks.iter().filter(|x| x.0 > 3000.0).count();
    let bikes = trips.get(&TripMode::Bike).cloned().unwrap_or_default();
    let long_bikes = bikes.iter().filter(|x| x.0 > 8000.0).count();
    println!("walks over 1.5 km {long_walks}, over 3 km {longer_walks}; rides over 8 km {long_bikes}");
    println!(
        "parking: search {:.0} real s per car trip ({:.1} clock min), circled {circled} ({:.1}%), parked at home/building {} lot {} kerb {} overflow {}",
        search / car_trips as f64,
        search / car_trips as f64 / 4.0,
        circled as f32 * 100.0 / car_trips as f32,
        parked[0],
        parked[1],
        parked[2],
        parked[3]
    );
    println!("car parks (used/spaces): {}", occ.join(", "));
    println!("drives timed against their ETA: {} | mean ETA {:.1} clock min, mean drive {:.1} (ratio {:.2}) | long walks with no other way {}, outings given up {}", eta.0, eta.1 / eta.0.max(1) as f64, eta.2 / eta.0.max(1) as f64, eta.2 / eta.1.max(0.001), noway.0, noway.1);
    println!(
        "private cars on the road at the 16-19h peak (max) {peak_cars}; mean speed all day {:.1} m/s ({:.0}% under 2 m/s), at the peak {:.1} m/s",
        speed_sum / speed_n.max(1) as f64,
        slow_n as f64 * 100.0 / speed_n.max(1) as f64,
        peak_speed_sum / peak_speed_n.max(1) as f64
    );
    let mut wv: Vec<_> = waits.into_iter().collect();
    wv.sort_by(|a, b| b.1.cmp(&a.1));
    println!("private drives sampled {drive_samples}, stopped (v<1) {:.0}%: {}", stopped_samples as f64 * 100.0 / drive_samples.max(1) as f64, wv.iter().map(|(k, n)| format!("{k} {:.0}%", *n as f64 * 100.0 / stopped_samples.max(1) as f64)).collect::<Vec<_>>().join(", "));
    let mut tm = tick_ms.clone();
    let mean = tick_ms.iter().sum::<f32>() / tick_ms.len().max(1) as f32;
    println!("tick ms mean {mean:.1} p50 {:.1} p95 {:.1}", q(&mut tm, 0.5), q(&mut tm, 0.95));
    println!("end: day {} people {} (was {pop0}) treasury {:.0} (was {cash0:.0}) | drive overhead stat {:.0}", w.clock.day(), w.citizens.len(), w.economy.treasury, w.vehicles.stats.drive_overhead);
    println!("  {}", planner(&w));
}
