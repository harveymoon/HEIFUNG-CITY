//! [r25-buses] Every bus line's stop-to-stop legs as planned: U-turns,
//! turning circles and detours longer than the shortest legal path (no
//! U-turn, no turning circle, permitted turns only, metres). Not part of the
//! game.
//!
//! cargo run --profile fast -p nd_sim --example r25_bus_legs_probe -- <save.ron> [near=x,y] [days=N]
//!
//! `near=x,y` also dumps the leg passing nearest that point lane by lane
//! (each lane's kind, turn, arrows, U-turn flag and the lanes beside it).
use glam::Vec2;
use nd_sim::traffic::LaneKind;
use nd_sim::World;
use std::cmp::Reverse;
use std::collections::BinaryHeap;

/// Shortest metres from (start, s0) to (goal, s1) over permitted lanes,
/// never a U-turn or a turning circle; lane changes cost nothing.
fn legal_metres(w: &World, start: u32, s0: f32, goal: u32, s1: f32) -> Option<f32> {
    let net = &w.traffic.net;
    if start == goal && s1 >= s0 {
        return Some(s1 - s0);
    }
    let n = net.lanes.len();
    let mut dist = vec![f32::INFINITY; n];
    let mut heap = BinaryHeap::new();
    // Metres to the end of each lane reached.
    dist[start as usize] = net.lanes[start as usize].length - s0;
    heap.push(Reverse(((dist[start as usize] * 100.0) as i64, start)));
    let mut best = f32::INFINITY;
    while let Some(Reverse((_, l))) = heap.pop() {
        let d = dist[l as usize];
        if d >= best {
            break;
        }
        let lane = &net.lanes[l as usize];
        let mut steps: Vec<(u32, f32)> = lane.next.iter().filter(|&&c| { let c = &net.lanes[c as usize]; c.permitted && !c.uturn && !c.turnaround }).map(|&c| (c, net.lanes[c as usize].length)).collect();
        // A lane change: the same metres to the end of the lane beside (roughly).
        for b in [lane.left, lane.right].into_iter().flatten() {
            if b != start {
                steps.push((b, net.lanes[b as usize].length - lane.length));
            }
        }
        for (c, add) in steps {
            if c == start {
                continue;
            }
            let nd = d + add;
            if c == goal {
                let at = nd - (net.lanes[c as usize].length - s1);
                if at < best {
                    best = at;
                }
            }
            if nd < dist[c as usize] - 0.01 {
                dist[c as usize] = nd;
                heap.push(Reverse(((nd * 100.0) as i64, c)));
            }
        }
    }
    best.is_finite().then_some(best)
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let mut w = World::read_save(&args[1]).expect("load");
    let near = args.iter().find_map(|a| a.strip_prefix("near=")).map(|s| {
        let (x, y) = s.split_once(',').unwrap();
        Vec2::new(x.parse().unwrap(), y.parse().unwrap())
    });
    let days: u32 = args.iter().find_map(|a| a.strip_prefix("days=")).map_or(0, |s| s.parse().unwrap());
    if let Some(ls) = args.iter().find_map(|a| a.strip_prefix("lanes=")) {
        for l in ls.split(',') {
            println!("{}", lane_line(&w, l.parse().unwrap()));
        }
        return;
    }
    report(&w, near);
    if days > 0 {
        let pop0 = w.citizens.len();
        let cash0 = w.economy.treasury;
        let mut m = nd_minds::RuleBasedMind::default();
        let t0 = std::time::Instant::now();
        let ticks = days as u64 * 1440;
        // Every bus's legs as driven: (line, leg) -> minutes each run.
        let mut on_leg: std::collections::HashMap<nd_sim::CarId, (usize, u64)> = Default::default();
        let mut runs: std::collections::BTreeMap<(String, usize), Vec<u64>> = Default::default();
        for _ in 0..ticks {
            w.tick(&mut m);
            let now = w.clock.tick;
            for (id, c) in &w.traffic.cars {
                let Some(b) = c.bus.as_ref() else { continue };
                let Some(r) = w.transit.routes.get(b.route) else { continue };
                let n = r.stops.len();
                match on_leg.get(&id).copied() {
                    Some((next, t0)) if next != b.next_stop => {
                        if t0 != u64::MAX && next != usize::MAX && b.next_stop == (next + 1) % n.max(1) {
                            runs.entry((format!("{:?}", b.route), (next + n - 1) % n)).or_default().push(now - t0);
                        }
                        on_leg.insert(id, (b.next_stop, now));
                    }
                    None => {
                        on_leg.insert(id, (b.next_stop, u64::MAX));
                    }
                    _ => {}
                }
            }
            on_leg.retain(|id, _| w.traffic.cars.contains_key(*id));
        }
        for ((line, leg), v) in &runs {
            let v: Vec<u64> = v.iter().copied().filter(|&x| x < 100_000).collect();
            if v.is_empty() {
                continue;
            }
            let mean = v.iter().sum::<u64>() as f64 / v.len() as f64;
            println!("  driven {line} leg {}->{}: {} runs, mean {:.0} min, max {} min", leg + 1, leg + 2, v.len(), mean, v.iter().max().unwrap());
        }
        let ms = t0.elapsed().as_secs_f64() * 1000.0 / ticks as f64;
        let bus = w.vehicles.stats.trips_yesterday[nd_sim::citizens::TripMode::Bus.index()];
        println!("after {days} day(s): day {} population {} -> {}, treasury {:.0} -> {:.0}, bus trips yesterday {bus}, tick {:.2} ms", w.clock.day(), pop0, w.citizens.len(), cash0, w.economy.treasury, ms);
        for (id, r) in &w.transit.routes {
            let n = r.stops.len();
            let legs: Vec<String> = (0..n).map(|i| { let (m, timed) = r.leg_minutes(i, w.config.traffic_seconds_per_tick); format!("{}{:.0}", if timed { "" } else { "~" }, m) }).collect();
            println!("  line {:?} {:?}: riders yesterday {} today {}, leg minutes [{}]", id, r.name, r.riders_yesterday, r.riders_today, legs.join(" "));
        }
        report(&w, None);
    }
}

fn report(w: &World, near: Option<Vec2>) {
    let net = &w.traffic.net;
    let mut flagged = 0;
    let mut legs_total = 0;
    let mut best_near: Option<(f32, nd_sim::transit::RouteId, usize)> = None;
    for (id, r) in &w.transit.routes {
        let n = r.stops.len();
        for i in 0..n {
            legs_total += 1;
            let Some(Some((lanes, s0, s1))) = r.leg_lanes.get(i) else {
                println!("line {:?} {:?} leg {}->{}: BROKEN", id, r.name, i + 1, (i + 1) % n + 1);
                continue;
            };
            let metres = nd_sim::geom::path_length(&net.polyline(lanes, *s0, *s1));
            let uturns: Vec<Vec2> = lanes.iter().filter(|&&l| net.lanes[l as usize].uturn).map(|&l| net.lanes[l as usize].points[0]).collect();
            let circles: Vec<Vec2> = lanes.iter().filter(|&&l| net.lanes[l as usize].turnaround).map(|&l| net.lanes[l as usize].points[0]).collect();
            let legal = legal_metres(w, lanes[0], *s0, *lanes.last().unwrap(), *s1);
            let extra = legal.map(|m| metres - m);
            let detour = legal.is_some_and(|m| metres > m * 1.3 + 1.0);
            let want = std::env::var("LEG").ok();
            if want.as_deref() == Some(format!("{:?}:{}", id, i + 1).as_str()) {
                best_near = Some((-1.0, id, i));
            } else if let Some(p) = near {
                let pl = net.polyline(lanes, *s0, *s1);
                let d = pl.iter().map(|q| q.distance(p)).fold(f32::INFINITY, f32::min);
                if best_near.is_none_or(|b| d < b.0) {
                    best_near = Some((d, id, i));
                }
            }
            if !uturns.is_empty() || !circles.is_empty() || detour || legal.is_none() {
                flagged += 1;
                println!(
                    "line {:?} {:?} leg {}->{} ({:.0},{:.0})->({:.0},{:.0}): {:.0} m, shortest legal {} (extra {}), U-turns {:?}, turning circles {:?}",
                    id, r.name, i + 1, (i + 1) % n + 1, r.stops[i].pos.x, r.stops[i].pos.y, r.stops[(i + 1) % n].pos.x, r.stops[(i + 1) % n].pos.y, metres,
                    legal.map_or("none".into(), |m| format!("{m:.0} m")), extra.map_or("-".into(), |e| format!("{e:.0} m")),
                    uturns.iter().map(|p| (p.x.round(), p.y.round())).collect::<Vec<_>>(), circles.iter().map(|p| (p.x.round(), p.y.round())).collect::<Vec<_>>()
                );
            }
        }
    }
    println!("legs {legs_total}, flagged {flagged}");
    for (id, r) in &w.transit.routes {
        for p in w.line_problems(id).iter().filter(|p| p.leg().is_some()) {
            println!("  line {:?} {:?}: {} [{}]{}", id, r.name, p, p.kind(), p.at().map_or(String::new(), |a| format!(" at ({:.0},{:.0})", a.x, a.y)));
        }
    }
    if let Some((_, id, i)) = best_near {
        let r = &w.transit.routes[id];
        let Some((lanes, s0, s1)) = r.leg_lanes[i].clone() else { return };
        println!("--- leg near the point: line {:?} {:?} leg {}->{} s0 {s0:.1} s1 {s1:.1}", id, r.name, i + 1, (i + 1) % r.stops.len() + 1);
        for (k, &l) in lanes.iter().enumerate() {
            println!("  {k:2} {}", lane_line(w, l));
        }
        if let Some((m, way)) = net.legal_metres(lanes[0], s0, *lanes.last().unwrap(), s1) {
            println!("--- shortest legal way: {m:.0} m");
            for (k, &l) in way.iter().enumerate() {
                println!("  {k:2} {}", lane_line(w, l));
            }
        }
    }
}

fn lane_line(w: &World, l: u32) -> String {
    let net = &w.traffic.net;
    let lane = &net.lanes[l as usize];
    let kind = match lane.kind {
        LaneKind::Road { segment, forward, index } => format!("road s{} {} idx{}", segment.0, if forward { "fwd" } else { "bwd" }, index),
        LaneKind::Connector { node, approach } => format!("conn n{} app{}", node.0, approach),
    };
    let nexts: Vec<String> = lane.next.iter().map(|&c| { let cl = &net.lanes[c as usize]; format!("{c}(t{}{}{}{})", cl.turn, if cl.permitted { "" } else { "X" }, if cl.uturn { "U" } else { "" }, if cl.turnaround { "O" } else { "" }) }).collect();
    format!(
        "lane {l} {kind} len {:.1} from ({:.0},{:.0}) to ({:.0},{:.0}) turn {} arrows {:#05b} U {} left {:?} right {:?} next [{}] cars {}",
        lane.length, lane.points[0].x, lane.points[0].y, lane.points.last().unwrap().x, lane.points.last().unwrap().y, lane.turn, lane.arrows, lane.uturn, lane.left, lane.right, nexts.join(" "), lane.cars.len()
    )
}
