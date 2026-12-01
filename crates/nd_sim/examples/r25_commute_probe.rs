//! [r25-commute] Where do the minutes of a trip to work go? Runs a saved
//! city some game days headless, follows every trip tick by tick and
//! prints, for trips from home that ended at work: per mode the share, the
//! clock minutes (median, p90, max), the split of those minutes (walking,
//! waiting, riding, driving, standing still...), the straight-line
//! distance and the speed; then the worst trips, the home-to-work
//! distances against a random pairing, and the day's totals.
//! `cargo run --profile fast -p nd_sim --example r25_commute_probe -- <save.ron> [days] [worst]`

use glam::Vec2;
use nd_minds::RuleBasedMind;
use nd_sim::citizens::{Activity, CitizenId, LifeStage, Purpose, TravelMode, TripMode};
use nd_sim::World;
use std::collections::HashMap;
use std::time::Instant;

const CATS: [&str; 13] = ["walk", "cycle", "to stop", "to car", "wait vehicle", "ride", "ride stopped", "drive", "drive stopped", "park search", "walk after", "standing", "other"];
const WALK: usize = 0;
const CYCLE: usize = 1;
const TO_STOP: usize = 2;
const TO_CAR: usize = 3;
const WAIT: usize = 4;
const RIDE: usize = 5;
const RIDE_STOP: usize = 6;
const DRIVE: usize = 7;
const DRIVE_STOP: usize = 8;
const SEARCH: usize = 9;
const WALK_AFTER: usize = 10;
const STAND: usize = 11;
const OTHER: usize = 12;

#[derive(Clone)]
struct Track {
    started: u64,
    /// The journey's first start from the home's door (`journey_since`),
    /// when this trip was begun again on the way; else `started`.
    since: u64,
    from_home: bool,
    start: Vec2,
    last: Vec2,
    mode: TripMode,
    cats: [u32; 13],
    path: f32,
    rode: bool,
    work_bound: bool,
    /// Shortest way on the walking network from the start to the job's door.
    net: f32,
}

struct Done {
    id: CitizenId,
    minutes: u32,
    mode: TripMode,
    cats: [u32; 13],
    crow: f32,
    path: f32,
    depart: u64,
    net: f32,
    bike: bool,
    car: bool,
}

fn pct(v: &[u32], p: usize) -> u32 {
    if v.is_empty() {
        0
    } else {
        v[(v.len() * p / 100).min(v.len() - 1)]
    }
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let days: u64 = args.get(2).and_then(|s| s.parse().ok()).unwrap_or(2);
    let worst: usize = args.get(3).and_then(|s| s.parse().ok()).unwrap_or(12);
    let mut w = World::from_save_bytes(&std::fs::read(&args[1]).unwrap()).expect("load");
    // What-if only: another time scale (seconds of motion per clock minute).
    if let Some(x) = std::env::var("R25_SECS").ok().and_then(|s| s.parse::<f32>().ok()) {
        w.config.traffic_seconds_per_tick = x;
        w.config.derive_speeds();
    }
    let mut stand_bike: HashMap<(i32, i32), u32> = HashMap::new();
    let mut stand_car: HashMap<(i32, i32), u32> = HashMap::new();
    // Why a cyclist on the way to work stands: [signal, zebra or junction
    // without lights, other crossing, in a queue behind one waiting, held
    // by a bike ahead, nothing recorded], and how long each wait at a
    // crossing has lasted so far (buckets of 5 minutes, 60+ last).
    let mut why_bike = [0u32; 6];
    let mut away = [[0u32; 2]; 4];
    // Journeys to work begun again on the way: (whole journey, last trip) minutes.
    let mut again: Vec<(u32, u32)> = Vec::new();
    let mut away_hours = [0u32; 24];
    let mut away_share: Vec<u32> = Vec::new();
    let mut wait_age = [0u32; 13];
    let mut cross_wait: HashMap<u32, u32> = HashMap::new();
    let mut m = RuleBasedMind::default();
    let secs = w.config.traffic_seconds_per_tick;
    println!("load day {} {:02}:{:02}; pop {}; seconds of motion per clock minute: {secs}; walk {:.1} m/tick bike {:.1} m/tick; half extent {:.0} m", w.clock.day(), w.clock.hour(), w.clock.minute(), w.citizens.len(), w.config.walk_speed, w.config.bike_speed, w.config.half_extent);
    if days == 0 {
        static_detours(&w, worst);
        return;
    }
    let mut tracks: HashMap<CitizenId, Track> = HashMap::new();
    let mut done: Vec<Done> = Vec::new();
    let (mut cut_work, mut other_trips) = (0u32, 0u32);
    let mut ticks = 0u64;
    let t0 = Instant::now();
    let end_day = w.clock.day() + days + 1;
    // To the first midnight unmeasured (trips under way at the load are part trips).
    let first = (w.clock.day() + 1) * 1440;
    while w.clock.day() < end_day {
        w.tick(&mut m);
        w.events.clear();
        ticks += 1;
        let tick = w.clock.tick;
        for (id, c) in w.citizens.iter() {
            let Some(mode) = c.commute.mode else {
                if let Some(t) = tracks.remove(&id) {
                    let at_work = matches!(c.activity, Activity::Working) && c.work.is_some() && c.inside == c.work;
                    if at_work && t.from_home && t.since >= first {
                        if t.since != t.started {
                            again.push(((tick - t.since) as u32, (tick - t.started) as u32));
                        }
                        done.push(Done { id, minutes: (tick - t.since) as u32, mode: t.mode, cats: t.cats, crow: t.start.distance(c.pos), path: t.path, depart: t.started, net: t.net, bike: c.owns_bike, car: c.owns_car });
                    } else if t.work_bound && t.from_home && !at_work {
                        cut_work += 1;
                    } else {
                        other_trips += 1;
                    }
                }
                continue;
            };
            let fresh = tracks.get(&id).is_none_or(|t| t.started != c.commute.started);
            if fresh {
                if let Some(t) = tracks.remove(&id) {
                    if t.work_bound && t.from_home {
                        cut_work += 1;
                    }
                }
                // Left from home but the trip began away from its door:
                // how far (under 80 m, 80-150, 150-400, 400+), and to work or not.
                if !c.commute.from_home && w.journeys.left_from.get(&id).is_some_and(|b| c.home == Some(*b)) {
                    if let Some(e) = c.home.and_then(|h| w.building_entrance(h)) {
                        let d = e.distance(c.prev_pos);
                        let k = if d < 80.0 { 0 } else if d < 150.0 { 1 } else if d < 400.0 { 2 } else { 3 };
                        let to_work = matches!(&c.activity, Activity::Traveling { purpose: Purpose::Work, .. } | Activity::Driving { purpose: Purpose::Work, .. });
                        away[k][to_work as usize] += 1;
                        // What they are: the hour they begin, and how far
                        // from the job's door against the home's.
                        if to_work && k > 0 {
                            away_hours[((tick / 60) % 24) as usize] += 1;
                            if let Some(j) = c.work.and_then(|b| w.building_entrance(b)) {
                                away_share.push((j.distance(c.prev_pos) / j.distance(e).max(1.0) * 100.0) as u32);
                            }
                        }
                    }
                }
                let net = if c.commute.from_home && tick >= first {
                    c.work.and_then(|b| w.building_entrance(b)).and_then(|e| w.walk.route(c.prev_pos, e)).map_or(0.0, |(pts, _)| pts.windows(2).map(|p| p[0].distance(p[1])).sum())
                } else {
                    0.0
                };
                tracks.insert(id, Track { started: c.commute.started, since: if c.commute.journey_since != 0 { c.commute.journey_since.min(c.commute.started) } else { c.commute.started }, from_home: c.commute.from_home, start: c.prev_pos, last: c.prev_pos, mode, cats: [0; 13], path: 0.0, rode: false, work_bound: false, net });
            }
            let t = tracks.get_mut(&id).unwrap();
            t.mode = mode;
            let moved = c.pos.distance(t.last);
            t.last = c.pos;
            if moved < 400.0 {
                t.path += moved;
            }
            let purpose = match &c.activity {
                Activity::Traveling { purpose, .. } | Activity::Driving { purpose, .. } | Activity::Passenger { purpose, .. } => Some(*purpose),
                _ => None,
            };
            if purpose == Some(Purpose::Work) || c.transit.is_some_and(|x| x.purpose == Purpose::Work) || c.to_car.as_ref().is_some_and(|x| x.purpose == Purpose::Work) {
                t.work_bound = true;
            }
            let cat = match &c.activity {
                Activity::Traveling { purpose, .. } => {
                    if moved < 0.3 {
                        STAND
                    } else if c.to_car.is_some() {
                        TO_CAR
                    } else if *purpose == Purpose::ToStop {
                        TO_STOP
                    } else if t.rode {
                        WALK_AFTER
                    } else if c.mode == TravelMode::Bike {
                        CYCLE
                    } else {
                        WALK
                    }
                }
                Activity::Waiting { .. } => WAIT,
                Activity::Riding { .. } | Activity::OnTrain { .. } | Activity::OnMetro { .. } | Activity::OnFerry { .. } | Activity::OnCable { .. } | Activity::Flying { .. } | Activity::Passenger { .. } => {
                    t.rode = true;
                    if moved < 1.0 {
                        RIDE_STOP
                    } else {
                        RIDE
                    }
                }
                Activity::Driving { .. } => {
                    t.rode = true;
                    if c.commute.search_since > 0 {
                        SEARCH
                    } else if moved < 1.0 {
                        DRIVE_STOP
                    } else {
                        DRIVE
                    }
                }
                _ => OTHER,
            };
            t.cats[cat] += 1;
            if t.from_home && t.work_bound && tick >= first {
                let cell = ((c.pos.x / 60.0).floor() as i32, (c.pos.y / 60.0).floor() as i32);
                if cat == STAND && c.mode == TravelMode::Bike {
                    *stand_bike.entry(cell).or_default() += 1;
                    let r = w.peds.riders.get(&id);
                    let k = match r {
                        Some(r) => match r.waiting {
                            Some((cr, since)) => {
                                wait_age[((tick.saturating_sub(since)) / 5).min(12) as usize] += 1;
                                *cross_wait.entry(cr).or_default() += 1;
                                let signal = w.peds.crossings.get(cr as usize).is_some_and(|i| i.signal.is_some());
                                match w.walk.crossings.get(cr as usize).map(|x| x.kind) {
                                    _ if signal => 0,
                                    Some(nd_sim::walk::CrossingKind::Junction | nd_sim::walk::CrossingKind::Zebra) => 1,
                                    _ => 2,
                                }
                            }
                            None if r.queue > 0 => 3,
                            None if r.held > 0 => 4,
                            None => 5,
                        },
                        None => 5,
                    };
                    why_bike[k] += 1;
                } else if cat == DRIVE_STOP {
                    *stand_car.entry(cell).or_default() += 1;
                }
            }
        }
        tracks.retain(|id, _| w.citizens.contains_key(*id));
    }
    let ms = t0.elapsed().as_secs_f64() * 1000.0 / ticks as f64;
    let workers = w.citizens.values().filter(|c| c.work.is_some()).count();
    println!("ran {ticks} ticks at {ms:.2} ms/tick; pop {} treasury {:.0} workers {workers}; trips to work from home measured {} over {days} days; work trips cut short {cut_work}; other trips {other_trips}", w.citizens.len(), w.economy.treasury, done.len());
    let mut all: Vec<u32> = done.iter().map(|d| d.minutes).collect();
    all.sort();
    println!("ALL: n {} clock minutes p25 {} p50 {} p75 {} p90 {} max {}", all.len(), pct(&all, 25), pct(&all, 50), pct(&all, 75), pct(&all, 90), all.last().copied().unwrap_or(0));
    println!("mode: share | clock min p50 p90 max | crow m p50 | path m mean | speed km/h by the clock (mean crow / mean min) | speed km/h in motion time | mean minutes by part");
    for mode in TripMode::ALL {
        let v: Vec<&Done> = done.iter().filter(|d| d.mode == mode).collect();
        if v.is_empty() {
            continue;
        }
        let mut mins: Vec<u32> = v.iter().map(|d| d.minutes).collect();
        mins.sort();
        let mut crow: Vec<u32> = v.iter().map(|d| d.crow as u32).collect();
        crow.sort();
        let n = v.len() as f32;
        let mean_min = mins.iter().sum::<u32>() as f32 / n;
        let mean_crow = v.iter().map(|d| d.crow).sum::<f32>() / n;
        let mean_path = v.iter().map(|d| d.path).sum::<f32>() / n;
        let kmh_clock = mean_crow / 1000.0 / (mean_min / 60.0);
        let kmh_motion = mean_crow / 1000.0 / (mean_min * secs / 3600.0);
        let parts: Vec<String> = (0..13).filter_map(|i| {
            let x = v.iter().map(|d| d.cats[i]).sum::<u32>() as f32 / n;
            (x >= 0.05).then(|| format!("{} {:.1}", CATS[i], x))
        }).collect();
        println!("{:>7}: {:4.1}% (n {}) | {} {} {} | {} | {:.0} | {:.2} | {:.1} | {}", mode.key(), 100.0 * n / done.len().max(1) as f32, v.len(), pct(&mins, 50), pct(&mins, 90), mins.last().unwrap(), pct(&crow, 50), mean_path, kmh_clock, kmh_motion, parts.join(", "));
    }
    // By straight-line distance band, all modes.
    println!("by distance: band | n | clock min p50 | modes");
    for (lo, hi) in [(0.0, 150.0), (150.0, 300.0), (300.0, 600.0), (600.0, 1000.0), (1000.0, 1500.0), (1500.0, 2500.0), (2500.0, 99999.0)] {
        let v: Vec<&Done> = done.iter().filter(|d| d.crow >= lo && d.crow < hi).collect();
        if v.is_empty() {
            continue;
        }
        let mut mins: Vec<u32> = v.iter().map(|d| d.minutes).collect();
        mins.sort();
        let modes: Vec<String> = TripMode::ALL.iter().filter_map(|m| {
            let n = v.iter().filter(|d| d.mode == *m).count();
            (n > 0).then(|| format!("{} {:.0}%", m.key(), 100.0 * n as f32 / v.len() as f32))
        }).collect();
        println!("  {lo:.0}-{hi:.0} m: {} | {} | {}", v.len(), pct(&mins, 50), modes.join(" "));
    }
    // Each mode by distance band: is the mode taken the quick one?
    println!("clock min p50 by band and mode (n):");
    for (lo, hi) in [(0.0, 300.0), (300.0, 600.0), (600.0, 1000.0), (1000.0, 1500.0), (1500.0, 99999.0)] {
        let cells: Vec<String> = TripMode::ALL.iter().filter_map(|m| {
            let mut mins: Vec<u32> = done.iter().filter(|d| d.mode == *m && d.crow >= lo && d.crow < hi).map(|d| d.minutes).collect();
            mins.sort();
            (mins.len() >= 5).then(|| format!("{} {} ({})", m.key(), pct(&mins, 50), mins.len()))
        }).collect();
        println!("  {lo:.0}-{hi:.0} m: {}", cells.join(", "));
    }
    // The way round: the shortest walk on the network against the straight
    // line, and what was really covered against that.
    println!("detours: mode | n with a walk route | network / straight line (sum) | covered / network (sum) | none found");
    for mode in TripMode::ALL {
        let v: Vec<&Done> = done.iter().filter(|d| d.mode == mode).collect();
        let r: Vec<&&Done> = v.iter().filter(|d| d.net > 0.0).collect();
        if r.is_empty() {
            continue;
        }
        let (net, crow, path) = r.iter().fold((0.0f32, 0.0f32, 0.0f32), |a, d| (a.0 + d.net, a.1 + d.crow, a.2 + d.path));
        println!("  {:>7}: {} | {:.2} | {:.2} | {}", mode.key(), r.len(), net / crow.max(1.0), path / net.max(1.0), v.len() - r.len());
    }
    // Who walks a long way, and do they own a bike or a car?
    let far: Vec<&Done> = done.iter().filter(|d| d.mode == TripMode::Walk && d.crow >= 600.0).collect();
    println!("walked 600 m or more: {} trips; of them bike owners {}, car owners {}", far.len(), far.iter().filter(|d| d.bike).count(), far.iter().filter(|d| d.car).count());
    let owners = (done.iter().filter(|d| d.bike).count(), done.iter().filter(|d| d.car).count());
    println!("of all trips to work: by bike owners {}, by car owners {}", owners.0, owners.1);
    for (what, map) in [("cyclists stand", &stand_bike), ("drivers stand", &stand_car)] {
        let mut v: Vec<((i32, i32), u32)> = map.iter().map(|(k, n)| (*k, *n)).collect();
        v.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
        let total: u32 = v.iter().map(|x| x.1).sum();
        let top: Vec<String> = v.iter().take(8).map(|((x, y), n)| format!("({},{}) {}", x * 60 + 30, y * 60 + 30, n)).collect();
        println!("where {what} (minutes in 60 m squares, total {total} in {} squares): {}", v.len(), top.join(", "));
    }
    {
        let mut whole: Vec<u32> = again.iter().map(|a| a.0).collect();
        let mut last: Vec<u32> = again.iter().map(|a| a.1).collect();
        whole.sort();
        last.sort();
        let p = |v: &Vec<u32>, q: usize| if v.is_empty() { 0 } else { v[(v.len() * q / 100).min(v.len() - 1)] };
        println!("journeys to work begun again on the way and timed whole (their time split below is the last trip's only): {}; whole journey p50 {} p90 {} max {} min; the last trip alone p50 {} p90 {} min", again.len(), p(&whole, 50), p(&whole, 90), whole.last().copied().unwrap_or(0), p(&last, 50), p(&last, 90));
    }
    away_share.sort();
    println!("of those to work from 80 m or more: by hour begun {away_hours:?}; what is left to the job's door as a share of home to job: p25 {}% p50 {}% p75 {}%", pct(&away_share, 25), pct(&away_share, 50), pct(&away_share, 75));
    println!("trips begun away from the home's door by people who last left home and not counted from home (other, to work): under 80 m {:?}, 80-150 m {:?}, 150-400 m {:?}, 400 m+ {:?}", away[0], away[1], away[2], away[3]);
    println!("why cyclists stand (minutes): at a signal {}, at a zebra or unlit junction crossing {}, at another crossing {}, queued behind one waiting {}, held by a bike ahead {}, no reason recorded {}", why_bike[0], why_bike[1], why_bike[2], why_bike[3], why_bike[4], why_bike[5]);
    println!("minutes stood at a crossing by how long the wait had lasted (0-5, 5-10, ... 60+): {wait_age:?}");
    let mut cw: Vec<(u32, u32)> = cross_wait.into_iter().collect();
    cw.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
    for (cr, n) in cw.iter().take(8) {
        if let Some(x) = w.walk.crossings.get(*cr as usize) {
            let signal = w.peds.crossings.get(*cr as usize).and_then(|i| i.signal);
            println!("  crossing {cr} at ({:.0},{:.0}) {:?} signal {signal:?} button {} bridged {}: {n} rider-minutes", x.mid.x, x.mid.y, x.kind, x.button, x.bridged);
        }
    }
    // When they set off.
    let mut by_hour = [0u32; 24];
    for d in &done {
        by_hour[((d.depart % 1440) / 60) as usize] += 1;
    }
    println!("departures by hour: {by_hour:?}");
    // The worst trips.
    done.sort_by(|a, b| b.minutes.cmp(&a.minutes));
    println!("worst trips:");
    for d in done.iter().take(worst) {
        let parts: Vec<String> = (0..13).filter(|i| d.cats[*i] > 0).map(|i| format!("{} {}", CATS[i], d.cats[i])).collect();
        let name = w.citizens.get(d.id).map_or(String::new(), |c| c.name.clone());
        println!("  {} min by {} crow {:.0} m path {:.0} m left {:02}:{:02} [{}] {name} {:?}", d.minutes, d.mode.key(), d.crow, d.path, (d.depart % 1440) / 60, d.depart % 60, parts.join(", "), d.id);
    }
    // Home to work as the crow flies, against a random pairing of the same
    // homes and jobs (job matching that ignores distance would match it).
    let pairs: Vec<(Vec2, Vec2)> = w.citizens.values().filter_map(|c| Some((w.building_entrance(c.home?)?, w.building_entrance(c.work?)?))).collect();
    if !pairs.is_empty() {
        let mut d: Vec<u32> = pairs.iter().map(|(a, b)| a.distance(*b) as u32).collect();
        d.sort();
        let n = pairs.len();
        let mut r: Vec<u32> = (0..n).map(|i| pairs[i].0.distance(pairs[(i * 7919 + 13) % n].1) as u32).collect();
        r.sort();
        println!("home to work, straight line: p25 {} p50 {} p75 {} p90 {} m; random pairing p50 {} p90 {} m ({} workers with a home)", pct(&d, 25), pct(&d, 50), pct(&d, 75), pct(&d, 90), pct(&r, 50), pct(&r, 90), n);
    }
    let mut wm: Vec<u32> = w.citizens.values().filter(|c| c.work.is_some() && c.work_trip_minutes() > 0).map(|c| c.work_trip_minutes()).collect();
    wm.sort();
    let adults: Vec<_> = w.citizens.values().filter(|c| c.stage() != LifeStage::Child && c.home.is_some()).collect();
    let stress = adults.iter().map(|c| c.stress.level).sum::<f32>() / adults.len().max(1) as f32;
    println!("smoothed trip-to-work minutes (the sim's own): p50 {} p90 {} max {}; stress mean {stress:.3}; left town total {}", pct(&wm, 50), pct(&wm, 90), wm.last().copied().unwrap_or(0), w.economy.emigrated_total);
}

/// No ticking: every worker's home door to job door, straight, on the
/// walking network and along the street centre lines.
fn static_detours(w: &World, worst: usize) {
    let len = |pts: &[Vec2]| pts.windows(2).map(|p| p[0].distance(p[1])).sum::<f32>();
    let mut rows: Vec<(f32, f32, f32, Vec2, Vec2)> = Vec::new();
    let mut none = 0;
    for c in w.citizens.values() {
        let (Some(h), Some(j)) = (c.home, c.work) else { continue };
        let (Some(hl), Some(jl)) = (w.building_lot(h), w.building_lot(j)) else { continue };
        let (a, b) = (hl.entrance(), jl.entrance());
        let crow = a.distance(b);
        if crow < 1.0 {
            continue;
        }
        let Some((pts, _)) = w.walk.route(a, b) else {
            none += 1;
            continue;
        };
        let net = len(&pts) + pts.first().map_or(0.0, |p| p.distance(a)) + pts.last().map_or(0.0, |p| p.distance(b));
        let street = w.roads.foot_path(hl.access_node, jl.access_node).map_or(0.0, |n| {
            let p: Vec<Vec2> = n.iter().map(|i| w.roads.nodes[i.0 as usize].pos).collect();
            len(&p)
        });
        rows.push((crow, net, street, a, b));
    }
    println!("static: {} workers with a home and a walking route, {none} with none", rows.len());
    println!("band | n | walking network / straight (sum; median of ratios) | street centre lines between access nodes / straight (sum)");
    for (lo, hi) in [(0.0, 150.0), (150.0, 300.0), (300.0, 600.0), (600.0, 1000.0), (1000.0, 1500.0), (1500.0, 99999.0), (0.0, 99999.0)] {
        let v: Vec<&(f32, f32, f32, Vec2, Vec2)> = rows.iter().filter(|r| r.0 >= lo && r.0 < hi).collect();
        if v.is_empty() {
            continue;
        }
        let (c, n, s) = v.iter().fold((0.0f32, 0.0f32, 0.0f32), |a, r| (a.0 + r.0, a.1 + r.1, a.2 + r.2));
        let mut ratios: Vec<f32> = v.iter().map(|r| r.1 / r.0).collect();
        ratios.sort_by(f32::total_cmp);
        println!("  {lo:.0}-{hi:.0} m: {} | {:.2}; {:.2} p90 {:.2} | {:.2}", v.len(), n / c, ratios[ratios.len() / 2], ratios[ratios.len() * 9 / 10], s / c);
    }
    rows.retain(|r| r.0 >= 300.0);
    rows.sort_by(|a, b| (b.1 / b.0).total_cmp(&(a.1 / a.0)));
    println!("worst detours of 300 m or more (straight, network, streets, from, to):");
    for r in rows.iter().take(worst) {
        println!("  {:.0} m straight, {:.0} m on foot, {:.0} m by street: ({:.0},{:.0}) -> ({:.0},{:.0})", r.0, r.1, r.2, r.3.x, r.3.y, r.4.x, r.4.y);
    }
    // The shape of the ratio: how many pairs at each detour.
    let mut hist = [0u32; 8];
    for r in &rows {
        hist[(((r.1 / r.0) - 1.0) / 0.25).clamp(0.0, 7.0) as usize] += 1;
    }
    println!("pairs of 300 m or more by detour 1.0, 1.25, ... 2.75+: {hist:?}");
}
