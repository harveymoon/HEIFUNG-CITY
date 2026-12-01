//! [r24-routing] The lane route search with landmarks (ALT) against the
//! plain search, on a save. Not part of the game.
//!
//! cargo run --profile fast -p nd_sim --example r24_routing_probe -- <save.ron> <mode> [ticks]
//!
//! Modes:
//! - `trips`: the trips of the cars on the road now, and as many random
//!   lane pairs, searched both ways: same cost? same route? lanes expanded
//!   and time each, searches at the cap.
//! - `day-alt` / `day-plain`: run `ticks` (default 1440, a day) with the
//!   landmarks on or off: searches, lanes expanded (mean, p99), time per
//!   search (mean, p99), searches at the cap, sim time, population and
//!   treasury.
//! - `grow`: lay a street grid out to 5.4 km from the centre (the 10.8 km
//!   map, tile ring 4) over the save's roads, then `trips` from the city to
//!   the far grid; with `ticks` > 0 also a day on it with the landmarks.
use nd_minds::RuleBasedMind;
use nd_sim::traffic::{landmark_build_stats, no_way_back_stats, record_route_searches, take_capped_searches, route_search_stats, set_lane_landmarks, take_route_samples, LaneId};
use nd_sim::World;

fn lcg(x: &mut u64) -> u64 {
    *x = x.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
    *x >> 33
}

fn pct(v: &mut [f32], p: f32) -> f32 {
    if v.is_empty() {
        return 0.0;
    }
    v.sort_by(|a, b| a.total_cmp(b));
    v[((v.len() as f32 * p) as usize).min(v.len() - 1)]
}

/// Search every pair both ways and report.
fn compare(w: &World, label: &str, pairs: &[(LaneId, f32, LaneId, f32, bool)]) {
    let net = &w.traffic.net;
    let (mut both, mut same_route, mut same_cost, mut worse, mut better) = (0, 0, 0, 0, 0);
    let (mut p_cap, mut a_cap, mut p_none, mut a_none) = (0, 0, 0, 0);
    let (mut pe, mut ae, mut pt, mut at): (Vec<f32>, Vec<f32>, Vec<f32>, Vec<f32>) = Default::default();
    let mut worst = 0.0f32;
    for &(a, sa, b, sb, replan) in pairs {
        let t0 = std::time::Instant::now();
        let (p, pc, pn) = net.probe_route(a, sa, b, sb, replan, false);
        pt.push(t0.elapsed().as_secs_f32() * 1000.0);
        let t1 = std::time::Instant::now();
        let (q, qc, qn) = net.probe_route(a, sa, b, sb, replan, true);
        at.push(t1.elapsed().as_secs_f32() * 1000.0);
        pe.push(pn as f32);
        ae.push(qn as f32);
        p_cap += pc as u32;
        a_cap += qc as u32;
        match (&p, &q) {
            (Some((pr, pcost)), Some((qr, qcost))) => {
                both += 1;
                same_route += (pr == qr) as u32;
                let rel = (qcost - pcost) / pcost.max(1.0);
                worst = worst.max(rel.abs());
                if rel.abs() <= 1e-4 {
                    same_cost += 1;
                } else if rel > 0.0 {
                    worse += 1;
                } else {
                    better += 1;
                }
            }
            (None, Some(_)) => p_none += 1,
            (Some(_), None) => a_none += 1,
            (None, None) => {}
        }
    }
    let n = pairs.len();
    let mean = |v: &[f32]| v.iter().sum::<f32>() / v.len().max(1) as f32;
    println!("== {label}: {n} searches");
    println!("  both found {both}: same route {same_route}, same cost (1e-4) {same_cost}, landmarks dearer {worse}, cheaper {better}; worst cost gap {:.2e}", worst);
    println!("  only the landmark search found a route {p_none} (plain at the cap {p_cap}); only the plain one {a_none}; landmark search at the cap {a_cap}");
    println!("  lanes expanded  plain mean {:.0} p99 {:.0} max {:.0} | landmarks mean {:.0} p99 {:.0} max {:.0}", mean(&pe), pct(&mut pe.clone(), 0.99), pct(&mut pe, 1.0), mean(&ae), pct(&mut ae.clone(), 0.99), pct(&mut ae, 1.0));
    println!("  ms per search   plain mean {:.3} p99 {:.3} | landmarks mean {:.3} p99 {:.3}", mean(&pt), pct(&mut pt.clone(), 0.99), mean(&at), pct(&mut at.clone(), 0.99));
}

/// The trips of the cars on the road now, and random road-lane pairs.
fn pairs(w: &World, random: usize) -> Vec<(LaneId, f32, LaneId, f32, bool)> {
    let net = &w.traffic.net;
    let mut out = Vec::new();
    for c in w.traffic.cars.values() {
        if c.idx + 1 >= c.route.len() {
            continue;
        }
        out.push((c.route[c.idx], c.s, *c.route.last().unwrap(), c.s_end, false));
    }
    let road: Vec<LaneId> = (0..net.lanes.len() as LaneId).filter(|&l| !net.lanes[l as usize].is_connector()).collect();
    let mut x = 24u64;
    for k in 0..random {
        let a = road[lcg(&mut x) as usize % road.len()];
        let b = road[lcg(&mut x) as usize % road.len()];
        out.push((a, net.lanes[a as usize].length * 0.5, b, net.lanes[b as usize].length * 0.5, k % 4 == 3));
    }
    out
}

fn landmarks(w: &World) {
    let t0 = std::time::Instant::now();
    match w.traffic.net.landmark_summary() {
        Some((l, bytes, ms)) => println!("landmarks {} over {} lanes: {:.1} MB, built in {ms:.0} ms ({:.0} ms with the step caches)", l.len(), w.traffic.net.lanes.len(), bytes as f64 / 1e6, t0.elapsed().as_secs_f32() * 1000.0),
        None => println!("no landmarks ({} lanes)", w.traffic.net.lanes.len()),
    }
}

fn day(w: &mut World, ticks: u64, alt: bool) {
    set_lane_landmarks(alt);
    let pop0 = w.citizens.len();
    let treas0 = w.economy.treasury;
    println!("start day {} {:02}h pop {} treasury {:.0} vehicles {} landmarks {}", w.clock.day(), w.clock.hour(), pop0, treas0, w.traffic.cars.len(), if alt { "on" } else { "off" });
    let s0 = route_search_stats();
    let b0 = landmark_build_stats();
    let nw0 = no_way_back_stats();
    let _ = take_capped_searches();
    let mut minds = RuleBasedMind::default();
    let _ = take_route_samples();
    record_route_searches(true);
    let started = std::time::Instant::now();
    let mut tick_ms: Vec<f32> = Vec::new();
    for k in 0..ticks {
        let t = std::time::Instant::now();
        w.tick(&mut minds);
        tick_ms.push(t.elapsed().as_secs_f32() * 1000.0);
        if k % 240 == 239 {
            eprintln!("  {} ticks {:.0}s", k + 1, started.elapsed().as_secs_f32());
        }
    }
    record_route_searches(false);
    let wall = started.elapsed().as_secs_f32();
    let s = take_route_samples();
    let s1 = route_search_stats();
    let b1 = landmark_build_stats();
    let n = s1.0 - s0.0;
    let mut e: Vec<f32> = s.iter().map(|x| x.0 as f32).collect();
    let mut us: Vec<f32> = s.iter().map(|x| x.1).collect();
    let total_ms = us.iter().map(|&u| u as f64).sum::<f64>() / 1000.0;
    let mean_e = e.iter().map(|&x| x as f64).sum::<f64>() / e.len().max(1) as f64;
    println!("route searches {n} ({} recorded), at the cap {}, over {} lanes expanded {}", s.len(), s1.1 - s0.1, nd_sim::traffic::ROUTE_EXPANSION_CAP, s.iter().filter(|x| x.0 as usize > nd_sim::traffic::ROUTE_EXPANSION_CAP).count());
    println!("  lanes expanded mean {mean_e:.0} p99 {:.0} max {:.0}", pct(&mut e.clone(), 0.99), pct(&mut e, 1.0));
    println!("  ms per search mean {:.3} p99 {:.3}; all searches {:.1} s of the day's sim", total_ms / s.len().max(1) as f64, pct(&mut us, 0.99) / 1000.0, total_ms / 1000.0);
    println!("  landmark builds {} ({:.0} ms); no route found by the look back from the goal {}", b1.0 - b0.0, b1.1 - b0.1, no_way_back_stats() - nw0);
    let capped = take_capped_searches();
    let mut kinds: std::collections::BTreeMap<String, u32> = Default::default();
    for &(a, b, avoid, step, trapped, replan) in &capped {
        *kinds.entry(format!("avoid {} step {step} in pocket {trapped} replan {replan}", avoid.min(3))).or_default() += 1;
        let _ = (a, b);
    }
    for (k, v) in &kinds {
        println!("  at the cap: {v} x {k}");
    }
    for &(a, b, avoid, _, _, _) in capped.iter().take(6) {
        let net = &w.traffic.net;
        let (pa, pb) = (net.lanes[a as usize].end(), net.lanes[b as usize].end());
        let again = net.probe_route(a, 0.0, b, net.lanes[b as usize].length, true, true);
        let plain = net.probe_route(a, 0.0, b, net.lanes[b as usize].length, true, false);
        println!("    ({:.0},{:.0}) -> ({:.0},{:.0}) avoid {avoid}: now, nothing avoided: landmarks {:?} capped {} expanded {}; plain {:?} capped {}", pa.x, pa.y, pb.x, pb.y, again.0.map(|r| r.1), again.1, again.2, plain.0.map(|r| r.1), plain.1);
    }
    println!("  tick ms mean {:.1} p99 {:.1}", tick_ms.iter().sum::<f32>() / tick_ms.len().max(1) as f32, pct(&mut tick_ms, 0.99));
    println!("end day {} pop {} ({:+}) treasury {:.0} ({:+.0}) vehicles {}", w.clock.day(), w.citizens.len(), w.citizens.len() as i64 - pop0 as i64, w.economy.treasury, w.economy.treasury - treas0, w.traffic.cars.len());
    println!("sim wall time {wall:.0}s (fast profile)");
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let mode = args.get(2).map_or("trips", |s| s.as_str());
    let ticks: u64 = args.get(3).and_then(|s| s.parse().ok()).unwrap_or(1440);
    let t0 = std::time::Instant::now();
    let mut w = World::read_save(&args[1]).expect("load");
    eprintln!("loaded in {:.1}s", t0.elapsed().as_secs_f32());
    match mode {
        "trips" => {
            landmarks(&w);
            let p = pairs(&w, 2000);
            compare(&w, "cars on the road now + 2000 random lane pairs", &p);
        }
        "day-alt" => day(&mut w, ticks, true),
        "day-plain" => day(&mut w, ticks, false),
        "grow" => {
            // The city's extent, from its lanes.
            let net = &w.traffic.net;
            let (mut lo, mut hi) = (glam::Vec2::splat(f32::MAX), glam::Vec2::splat(f32::MIN));
            for l in &net.lanes {
                lo = lo.min(l.end());
                hi = hi.max(l.end());
            }
            println!("city lanes span ({:.0},{:.0}) to ({:.0},{:.0}); {} lanes", lo.x, lo.y, hi.x, hi.y, net.lanes.len());
            // A grid of streets every 300 m out to 5.4 km over the city
            // (where its lines cross the city's streets they make junctions).
            let half = 5400.0f32;
            let step = 300.0f32;
            let mut k = -half;
            let t = std::time::Instant::now();
            while k <= half + 1.0 {
                let lanes = if (k / step).round() as i32 % 4 == 0 { 2 } else { 1 };
                for (a, b) in [(glam::Vec2::new(-half, k), glam::Vec2::new(half, k)), (glam::Vec2::new(k, -half), glam::Vec2::new(k, half))] {
                    w.roads.add_polyline(&[a, b], lanes, lanes);
                }
                k += step;
            }
            w.traffic.rebuild(&w.roads);
            println!("grid laid and lanes rebuilt in {:.1}s: {} lanes", t.elapsed().as_secs_f32(), w.traffic.net.lanes.len());
            landmarks(&w);
            let net = &w.traffic.net;
            let city: Vec<LaneId> = (0..net.lanes.len() as LaneId).filter(|&l| { let e = net.lanes[l as usize].end(); !net.lanes[l as usize].is_connector() && e.cmpge(lo).all() && e.cmple(hi).all() }).collect();
            let far: Vec<LaneId> = (0..net.lanes.len() as LaneId).filter(|&l| !net.lanes[l as usize].is_connector() && net.lanes[l as usize].end().abs().max_element() > 4000.0).collect();
            let mut x = 7u64;
            let mut p = Vec::new();
            for i in 0..600 {
                let a = city[lcg(&mut x) as usize % city.len()];
                let b = far[lcg(&mut x) as usize % far.len()];
                let (a, b) = if i % 2 == 0 { (a, b) } else { (b, a) };
                p.push((a, net.lanes[a as usize].length * 0.5, b, net.lanes[b as usize].length * 0.5, i % 4 == 3));
            }
            compare(&w, "city <-> far grid (ring 4, 10.8 km)", &p);
            let mut p = Vec::new();
            for i in 0..200 {
                let a = far[lcg(&mut x) as usize % far.len()];
                let b = far[lcg(&mut x) as usize % far.len()];
                p.push((a, net.lanes[a as usize].length * 0.5, b, net.lanes[b as usize].length * 0.5, i % 4 == 3));
            }
            compare(&w, "far grid <-> far grid", &p);
            if ticks > 0 {
                day(&mut w, ticks, true);
            }
        }
        _ => eprintln!("modes: trips, day-alt, day-plain, grow"),
    }
}
