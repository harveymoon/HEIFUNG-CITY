//! [r27-yield] (PT31-26) The yield census on a save, over `hours` (default
//! 48): every tick, each vehicle standing to give way at a junction: the
//! rule that held it, its movement, the vehicle it gave way to and that
//! one's movement, whether the two really cross or merge (the junction's
//! conflict table), how far the other was from the point, the junction
//! kind and the seconds lost; grouped real against false, by cause, with
//! the junctions losing the most. Then the traffic truth around it: the
//! share of stopped time by reason, private car speed and car trip time,
//! the queue on Route 88 before the Lotus Skyway exit (DC2) and the
//! vehicles through that junction an hour, crashes, car share of trips,
//! people, treasury and tick time.
//!
//! `ND_YIELD_LEGACY=1` runs the give-way rules as they were before r27
//! (the "before"). `ND_WATCH=x,y` sets the junction watched (default
//! Harvey's ramp terminal at (-114,-644)).
//!
//! cargo run --profile fast -p nd_sim --example r27_yield_probe -- save.ron [hours]

use nd_sim::citizens::TripMode;
use nd_sim::traffic::{ConflictKind, Wait};
use nd_sim::World;
use std::collections::{HashMap, HashSet};
use std::time::Instant;

/// Traffic seconds a tick.
const TICK_S: f64 = 4.0;

fn q(v: &mut [f32], f: f32) -> f32 {
    if v.is_empty() {
        return 0.0;
    }
    v.sort_by(|a, b| a.total_cmp(b));
    v[((v.len() as f32 - 1.0) * f).round() as usize]
}

#[derive(Default, Clone)]
struct Tally {
    n: u64,
    secs: f64,
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let src = args.get(1).cloned().expect("save path");
    let hours: u64 = args.get(2).and_then(|s| s.parse().ok()).unwrap_or(48);
    let legacy = std::env::var("ND_YIELD_LEGACY").is_ok_and(|v| v == "1");
    let watch = std::env::var("ND_WATCH")
        .ok()
        .and_then(|s| {
            let mut it = s.split(',').map(|x| x.trim().parse::<f32>());
            Some(glam::Vec2::new(it.next()?.ok()?, it.next()?.ok()?))
        })
        .unwrap_or(glam::Vec2::new(-114.0, -644.0));
    let t0 = Instant::now();
    let mut w = World::read_save(&src).expect("load");
    w.traffic.yield_legacy = legacy;
    println!(
        "loaded {src} in {:.1}s: day {} {:02}:{:02} people {} treasury {:.0} | give-way rules: {}",
        t0.elapsed().as_secs_f32(),
        w.clock.day(),
        w.clock.hour(),
        w.clock.minute_of_day() % 60,
        w.citizens.len(),
        w.economy.treasury,
        if legacy { "LEGACY (before r27)" } else { "r27 conflict table" }
    );
    // Junctions near the watched point (Harvey's ramp terminal: nodes 4157 and 4163 on DC2).
    let watched: HashSet<u32> = w.roads.nodes.iter().enumerate().filter(|(_, n)| n.pos.distance(watch) < 25.0).map(|(i, _)| i as u32).collect();
    println!("watched junction nodes near ({:.0},{:.0}): {:?}", watch.x, watch.y, { let mut v: Vec<_> = watched.iter().collect(); v.sort(); v });
    let conflicts: usize = w.traffic.net.conflicts.iter().map(|c| c.len()).sum();
    println!("conflict table: {} entries over {} lanes", conflicts, w.traffic.net.lanes.len());
    let (pop0, cash0) = (w.citizens.len(), w.economy.treasury);
    let mut minds = nd_minds::RuleBasedMind::default();
    let start = w.clock.tick;
    let end = start + hours * 60;
    // Census: (rule, junction kind, verdict) -> tally; per node false seconds.
    let mut census: HashMap<(String, String, &'static str), Tally> = HashMap::new();
    let mut by_node: HashMap<u32, (f64, f64)> = HashMap::new();
    let mut examples: HashMap<u32, String> = HashMap::new();
    let mut other_yield = Tally::default();
    let mut other_kind: HashMap<String, f64> = HashMap::new();
    let mut verdicts: HashMap<&'static str, Tally> = HashMap::new();
    let mut stop_waits: HashMap<String, u64> = HashMap::new();
    let (mut drive_samples, mut stopped_samples) = (0u64, 0u64);
    let (mut speed_sum, mut speed_n) = (0.0f64, 0u64);
    let mut tick_ms: Vec<f32> = Vec::new();
    let mut crashes = 0u32;
    let mut last_crash = w.driving.crashes_today;
    let mut total = [0u32; 16];
    let mut last = w.vehicles.stats.trips_today;
    // Route 88 / Lotus Skyway: stopped vehicles on highway and slip lanes within 400 m, per tick; through the watched junction.
    let (mut q_sum, mut q_max, mut q_n, mut stall_sum) = (0u64, 0u32, 0u64, 0u64);
    let mut on_conn: HashMap<nd_sim::traffic::CarId, bool> = HashMap::new();
    let mut through = 0u64;
    let mut through_by_hour: HashMap<u64, u64> = HashMap::new();
    let mut seen_trips: HashSet<(nd_sim::citizens::CitizenId, u64)> = HashSet::new();
    let mut car_trip_min: Vec<f32> = Vec::new();
    let mut car_trip_kmh: Vec<f32> = Vec::new();
    let collect = |w: &World, seen: &mut HashSet<_>, mins: &mut Vec<f32>, kmh: &mut Vec<f32>| {
        for (id, _) in w.citizens.iter() {
            for t in w.travel.trips(id) {
                if t.depart < start || !t.done || !seen.insert((id, t.depart)) {
                    continue;
                }
                if t.events & nd_sim::travel_log::ev::CUT != 0 || t.modes & nd_sim::travel_log::mode_bit(TripMode::Car) == 0 || t.modes & nd_sim::travel_log::MODE_LIFT != 0 {
                    continue;
                }
                let d = match (t.from.and_then(|b| w.building_entrance(b)), t.to.and_then(|b| w.building_entrance(b))) {
                    (Some(a), Some(b)) => a.distance(b),
                    _ => continue,
                };
                mins.push(t.minutes as f32);
                // Door to door, crow distance over traffic time (4 s a clock minute).
                if t.minutes > 0 {
                    kmh.push(d / (t.minutes as f32 * TICK_S as f32) * 3.6);
                }
            }
        }
    };
    while w.clock.tick < end {
        let t = Instant::now();
        w.tick(&mut minds);
        tick_ms.push(t.elapsed().as_secs_f32() * 1000.0);
        w.drain_events();
        let st = &w.vehicles.stats;
        let now = st.trips_today;
        for i in 0..now.len().min(16) {
            total[i] += if now[i] >= last[i] { now[i] - last[i] } else { now[i] };
        }
        last = now;
        let cr = w.driving.crashes_today;
        crashes += if cr >= last_crash { cr - last_crash } else { cr };
        last_crash = cr;
        let tr = &w.traffic;
        let mut queue = 0u32;
        for (id, c) in tr.cars.iter() {
            if c.entering || c.in_stunt() {
                continue;
            }
            let Some(&here) = c.route.get(c.idx) else { continue };
            let lane = &tr.net.lanes[here as usize];
            // The watched junction's throughput.
            let at_watch = matches!(lane.kind, nd_sim::traffic::LaneKind::Connector { node, .. } if watched.contains(&node.0));
            let was = on_conn.insert(id, at_watch).unwrap_or(false);
            if at_watch && !was {
                through += 1;
                *through_by_hour.entry(w.clock.hour() as u64).or_default() += 1;
            }
            if (lane.highway || lane.ramp) && c.pos.distance(watch) < 400.0 && c.v < 1.0 {
                queue += 1;
                if c.stalled > 60.0 {
                    stall_sum += 1;
                }
            }
            if c.owned.is_some() {
                speed_sum += c.v as f64;
                speed_n += 1;
                if matches!(c.errand, nd_sim::vehicle::Errand::Trip | nd_sim::vehicle::Errand::ToLot(_)) {
                    drive_samples += 1;
                    if c.v < 1.0 {
                        stopped_samples += 1;
                        let k = if c.hold > 0.0 { format!("hold/{:?}", c.wait) } else { format!("{:?}", c.wait) };
                        *stop_waits.entry(k).or_default() += 1;
                    }
                }
            }
            if c.wait != Wait::Yield || c.v >= 1.0 {
                continue;
            }
            let Some(y) = tr.yield_census(id) else {
                other_yield.n += 1;
                other_yield.secs += TICK_S;
                let r = format!("{:?}", tr.stop_reason(id));
                let r = r.split(|ch: char| ch == '(' || ch == ' ' || ch == '{').next().unwrap_or("").to_string();
                let on_conn = tr.net.lanes[here as usize].is_connector();
                let mut extra = String::new();
                if matches!(r.as_str(), "Pedestrians" | "Jaywalker") {
                    // The crossing it stops for and how far the nearest walker
                    // or rider on it is from where this car's lane crosses.
                    let mut base = -c.s;
                    let mut found = None;
                    for k in c.idx..(c.idx + 6).min(c.route.len()) {
                        let l = c.route[k];
                        for m in [&tr.peds.holds, &tr.peds.watch] {
                            if let Some(h) = m.get(&l).and_then(|hs| hs.iter().filter(|h| base + h.s >= -0.5 && base + h.s < 60.0).min_by(|a, b| a.s.total_cmp(&b.s))) {
                                if found.is_none() {
                                    found = Some((l, *h));
                                }
                            }
                        }
                        base += tr.net.lanes[l as usize].length;
                    }
                    if let Some((l, h)) = found {
                        let (p, _) = tr.net.lanes[l as usize].point_at(h.s + h.depth * 0.5);
                        let d = w.peds.occupants.iter().filter(|o| o.0 == h.crossing).filter_map(|o| w.citizens.get(o.1)).map(|cz| cz.pos.distance(p)).fold(f32::INFINITY, f32::min);
                        extra = format!(" [walker {}]", if d < 3.5 { "in its lane" } else if d < 7.0 { "next lane" } else if d < 12.0 { "7-12 m" } else if d.is_finite() { "over 12 m" } else { "none on it" });
                    }
                }
                if r == "GiveWay" && !on_conn {
                    let lane = &tr.net.lanes[here as usize];
                    let next_conn = c.route.get(c.idx + 1).is_some_and(|&n| tr.net.lanes[n as usize].is_connector());
                    let to_line = lane.length - c.s;
                    let siren = tr.cars.values().any(|o| o.siren && o.pos.distance(c.pos) < 120.0);
                    extra = format!(" [next conn {next_conn}, line {}, siren {siren}]", if to_line < 10.0 { "<10" } else if to_line < 60.0 { "<60" } else { ">60" });
                }
                *other_kind.entry(format!("{r}{}{extra}", if on_conn { " (in the box)" } else { "" })).or_default() += TICK_S;
                continue;
            };
            let verdict: &'static str = match (y.to, y.meet) {
                (None, _) if y.rule == nd_sim::traffic::YieldRule::Stop => "real: stop line",
                (None, _) => "unnamed",
                (Some(_), None) => "FALSE: paths never meet",
                (Some(_), Some(_)) if y.to_v < 0.5 && y.to_dist.is_some_and(|d| d > 1.5) => "FALSE: other stands short of the point",
                (Some(_), Some(ConflictKind::Merge)) => "real: merge",
                (Some(_), Some(ConflictKind::Cross)) => "real: cross",
            };
            let e = census.entry((format!("{:?}", y.rule), format!("{:?}", y.junction), verdict)).or_default();
            e.n += 1;
            e.secs += TICK_S;
            let v = verdicts.entry(verdict).or_default();
            v.n += 1;
            v.secs += TICK_S;
            let nd = by_node.entry(y.node.0).or_default();
            if verdict.starts_with("FALSE") {
                nd.0 += TICK_S;
                examples.entry(y.node.0).or_insert_with(|| {
                    let o = y.to.and_then(|o| tr.cars.get(o));
                    format!(
                        "d{} {:02}:{:02} car {:?} turn {} on conn {} at ({:.1},{:.1}) gives way ({:?}) to {:?} turn {:?} conn {:?} at {:?} v {:.1} stalled {:.0}",
                        w.clock.day(),
                        w.clock.hour(),
                        w.clock.minute_of_day() % 60,
                        id,
                        y.turn,
                        y.conn,
                        c.pos.x,
                        c.pos.y,
                        y.rule,
                        y.to,
                        y.to_turn,
                        y.to_conn,
                        o.map(|o| (o.pos.x.round(), o.pos.y.round())),
                        y.to_v,
                        y.to_stalled
                    )
                });
            } else {
                nd.1 += TICK_S;
            }
        }
        on_conn.retain(|id, _| tr.cars.contains_key(*id));
        q_sum += queue as u64;
        q_max = q_max.max(queue);
        q_n += 1;
        if (w.clock.tick - start) % 360 == 0 {
            collect(&w, &mut seen_trips, &mut car_trip_min, &mut car_trip_kmh);
        }
        if (w.clock.tick - start) % 720 == 0 {
            let f: f64 = verdicts.iter().filter(|(k, _)| k.starts_with("FALSE")).map(|(_, v)| v.secs).sum();
            let r: f64 = verdicts.iter().filter(|(k, _)| !k.starts_with("FALSE")).map(|(_, v)| v.secs).sum();
            println!("  d{} {:02}h: give-way seconds false {:.0} real {:.0}; queue by the watched exit now {queue}", w.clock.day(), w.clock.hour(), f, r);
        }
    }
    collect(&w, &mut seen_trips, &mut car_trip_min, &mut car_trip_kmh);
    println!("=== over {hours} h ({}) ===", if legacy { "LEGACY rules" } else { "r27 rules" });
    let all: f64 = verdicts.values().map(|v| v.secs).sum::<f64>() + other_yield.secs;
    println!("give-way census: {:.0} vehicle-seconds standing to give way ({} samples)", all, verdicts.values().map(|v| v.n).sum::<u64>() + other_yield.n);
    let mut vv: Vec<_> = verdicts.iter().collect();
    vv.sort_by(|a, b| b.1.secs.total_cmp(&a.1.secs));
    for (k, v) in &vv {
        println!("  {k}: {:.0} s ({:.0}%)", v.secs, v.secs * 100.0 / all.max(1.0));
    }
    println!("  not at a junction's give-way (pedestrians, roundabout entry, siren, in the box): {:.0} s ({:.0}%)", other_yield.secs, other_yield.secs * 100.0 / all.max(1.0));
    let mut ok: Vec<_> = other_kind.iter().collect();
    ok.sort_by(|a, b| b.1.total_cmp(a.1));
    println!("    of which: {}", ok.iter().map(|(k, v)| format!("{k} {v:.0} s")).collect::<Vec<_>>().join(", "));
    println!("by rule / junction kind / verdict:");
    let mut cv: Vec<_> = census.iter().collect();
    cv.sort_by(|a, b| b.1.secs.total_cmp(&a.1.secs));
    for ((r, j, v), t) in cv.iter().take(24) {
        println!("  {r:9} {j:13} {v:40} {:7.0} s  n {}", t.secs, t.n);
    }
    let mut nv: Vec<_> = by_node.iter().collect();
    nv.sort_by(|a, b| b.1 .0.total_cmp(&a.1 .0));
    println!("junctions losing the most to false give-way (node, pos, false s, real s):");
    for (n, (f, r)) in nv.iter().take(12) {
        if *f <= 0.0 {
            break;
        }
        let p = w.roads.nodes[**n as usize].pos;
        println!("  node {n} ({:.0},{:.0}) false {f:.0} real {r:.0}{} | {}", p.x, p.y, if watched.contains(n) { " [WATCHED]" } else { "" }, examples.get(n).cloned().unwrap_or_default());
    }
    let wf: f64 = by_node.iter().filter(|(n, _)| watched.contains(n)).map(|(_, v)| v.0).sum();
    let wr: f64 = by_node.iter().filter(|(n, _)| watched.contains(n)).map(|(_, v)| v.1).sum();
    println!("watched junction: give-way false {wf:.0} s, real {wr:.0} s; vehicles through {through} ({:.0} an hour); by hour {:?}", through as f64 / hours as f64, { let mut v: Vec<_> = through_by_hour.into_iter().collect(); v.sort(); v });
    println!("queue on highway/slip lanes within 400 m of it (stopped vehicles): mean {:.1} max {q_max}; stopped over a minute mean {:.1}", q_sum as f64 / q_n.max(1) as f64, stall_sum as f64 / q_n.max(1) as f64);
    let mut wv: Vec<_> = stop_waits.into_iter().collect();
    wv.sort_by(|a, b| b.1.cmp(&a.1));
    println!("private drives sampled {drive_samples}, stopped (v<1) {:.0}%: {}", stopped_samples as f64 * 100.0 / drive_samples.max(1) as f64, wv.iter().map(|(k, n)| format!("{k} {:.0}%", *n as f64 * 100.0 / stopped_samples.max(1) as f64)).collect::<Vec<_>>().join(", "));
    println!("private cars on the road: mean speed {:.2} m/s", speed_sum / speed_n.max(1) as f64);
    let n = car_trip_min.len();
    let mean_min = car_trip_min.iter().sum::<f32>() / n.max(1) as f32;
    println!("car trips finished {n}: clock min mean {mean_min:.0} p50 {:.0} p90 {:.0} | door to door km/h p50 {:.1}", q(&mut car_trip_min, 0.5), q(&mut car_trip_min, 0.9), q(&mut car_trip_kmh, 0.5));
    let tot: u32 = total.iter().sum();
    println!("trips begun {tot}: car {:.1}% bike {:.1}% walk {:.1}%", total[TripMode::Car.index()] as f64 * 100.0 / tot.max(1) as f64, total[TripMode::Bike.index()] as f64 * 100.0 / tot.max(1) as f64, total[TripMode::Walk.index()] as f64 * 100.0 / tot.max(1) as f64);
    println!("crashes {crashes}");
    let mut tm = tick_ms.clone();
    let mean = tick_ms.iter().sum::<f32>() / tick_ms.len().max(1) as f32;
    println!("tick ms mean {mean:.1} p50 {:.1} p95 {:.1}", q(&mut tm, 0.5), q(&mut tm, 0.95));
    println!("end: day {} people {} (was {pop0}) treasury {:.0} (was {cash0:.0})", w.clock.day(), w.citizens.len(), w.economy.treasury);
    println!("DONE");
}
