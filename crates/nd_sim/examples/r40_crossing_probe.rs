//! [r40-crossing] Runs a saved city and watches its level crossings: how long
//! each stays shut, how long trains stand held at one, and, the first time a
//! crossing has been shut past the limit, what is standing in and around its
//! box (vehicles with their lanes and waits, people near it). Not part of
//! the game.
//!
//! `cargo run --profile fast -p nd_sim --features probes --example r40_crossing_probe -- <save.ron> [ticks] [skip] [out.ron]`
//! `skip`: ticks run first without watching (to get to a moment quickly);
//! `out.ron`: the world is saved there after `skip` ticks.
use nd_minds::{HybridMind, MockBackend};
use nd_sim::World;
use std::collections::HashMap;

/// A crossing or a train standing this long (seconds) is held for good.
const LIMIT_S: f32 = 600.0;

fn dump(w: &World, k: usize) {
    let c = &w.level_crossings()[k];
    let net = &w.traffic.net;
    println!(
        "  crossing {k} at ({:.0},{:.0}) node {:?} phase {} closure {:.0} s trains_held {} reach {:.1}",
        c.pos.x, c.pos.y, c.node, c.phase.label(), c.closure_seconds, c.trains_held, c.reach
    );
    if let Some(inter) = net.node_intersection.get(c.node.0 as usize).and_then(|&i| net.intersections.get(i)) {
        for &(l, _) in &inter.connectors {
            let lane = &net.lanes[l as usize];
            println!("    connector {l} len {:.1} cars {:?} next {:?}", lane.length, lane.cars, lane.next.iter().map(|&n| (n, net.lanes[n as usize].length)).collect::<Vec<_>>());
        }
    }
    for (id, car) in w.traffic.cars.iter() {
        if car.pos.distance(c.pos) > 30.0 {
            continue;
        }
        let here = car.route[car.idx];
        let lane = &net.lanes[here as usize];
        let ahead: Vec<String> = car
            .route
            .iter()
            .skip(car.idx + 1)
            .take(3)
            .map(|&n| {
                let l = &net.lanes[n as usize];
                format!("{n}(len {:.1} conn {} green {} closed {} cars {})", l.length, l.is_connector(), l.green, l.rail_closed, l.cars.len())
            })
            .collect();
        println!(
            "    car {id:?} {:?} len {:.1} at ({:.1},{:.1}) v {:.1} lane {here} (len {:.1} conn {}) s {:.1} wait {:?} reason {:?} stalled {:.0} ahead {:?}",
            w.vehicle_role(id),
            car.length(),
            car.pos.x,
            car.pos.y,
            car.v,
            lane.length,
            lane.is_connector(),
            car.s,
            car.wait,
            car.reason,
            car.stalled,
            ahead
        );
    }
    for (id, p) in w.citizens.iter() {
        if p.inside.is_none() && p.pos.distance(c.pos) < 25.0 {
            let d = format!("{:?}", p.activity);
            let walk = w.peds.walkers.get(&id).map(|x| format!("base ({:.1},{:.1}) crossing {:?} waiting {:?}", x.base.x, x.base.y, x.crossing, x.waiting));
            let next = match &p.activity {
                nd_sim::citizens::Activity::Traveling { path, idx, .. } => path.iter().skip(idx.saturating_sub(1)).take(3).map(|v| format!("({:.1},{:.1})", v.x, v.y)).collect::<Vec<_>>().join(" "),
                _ => String::new(),
            };
            println!("    person {id:?} {} at ({:.1},{:.1}) {} | walk {walk:?} next {next}", p.name, p.pos.x, p.pos.y, &d[..d.len().min(60)]);
        }
    }
}

/// Every junction arm whose far end is a level crossing: the piece's length,
/// the crosswalk's set-back from the junction and the crosswalk's corners
/// against the crossing's band.
fn arms_report(w: &World) {
    let roads = &w.roads;
    for c in w.level_crossings() {
        let n = nd_sim::Vec2::new(-c.rail_dir.y, c.rail_dir.x);
        for &sid in &roads.node(c.node).segments {
            let seg = roads.segment(sid);
            if !seg.alive || !seg.is_street() {
                continue;
            }
            let far = if seg.a == c.node { seg.b } else { seg.a };
            if !nd_sim::walk::is_junction(roads, far) {
                continue;
            }
            let (pa, pb) = roads.segment_points(sid);
            let jp = roads.node(far).pos;
            let d = (c.pos - jp).normalize_or_zero();
            // As the walk graph lays it (`walk::build`: at most 0.8 of the piece).
            let set = nd_sim::walk::crosswalk_setback(roads, far, sid).min(pa.distance(pb) * 0.8);
            let mid = jp + d * set;
            let off = seg.half_width() + nd_sim::zoning::SIDEWALK * 0.55;
            let right = nd_sim::Vec2::new(-d.y, d.x);
            let near = [-1.0f32, 1.0].iter().flat_map(|&a| [-1.0f32, 1.0].map(|b| mid + right * off * a + d * nd_sim::walk::CROSSWALK_HALF * b)).map(|p| ((p - c.pos).dot(n)).abs()).fold(f32::MAX, f32::min);
            println!(
                "crossing ({:.0},{:.0}) junction ({:.0},{:.0}) piece {:.1} m hw {:.1} setback {:.1} junction r {:.1} crossing stop {:.1}: crosswalk {:.1} m from the track, band {:.1}{}",
                c.pos.x, c.pos.y, jp.x, jp.y, pa.distance(pb), seg.half_width(), set,
                w.traffic.net.node_radius.get(far.0 as usize).copied().unwrap_or(0.0),
                nd_sim::level_crossing::stop_radius(roads, c.node).unwrap_or(0.0),
                near, nd_sim::level_crossing::WALK_BAND,
                if near < nd_sim::level_crossing::WALK_BAND { "  IN THE BOX" } else { "" }
            );
        }
    }
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let mut w = World::read_save(&args[1]).expect("load");
    let ticks: u64 = args.get(2).and_then(|s| s.parse().ok()).unwrap_or(4320);
    let skip: u64 = args.get(3).and_then(|s| s.parse().ok()).unwrap_or(0);
    if ticks == 0 {
        arms_report(&w);
        return;
    }
    let mut minds = HybridMind::new(Box::new(MockBackend::default()));
    for _ in 0..skip {
        w.tick(&mut minds);
        w.drain_events();
    }
    if let Some(out) = args.get(4) {
        std::fs::write(out, w.to_ron().unwrap()).unwrap();
        println!("saved {out} at day {} {}", w.clock.day() + 1, w.clock.format_hhmm());
    }
    let end = w.clock.tick + ticks;
    println!("start day {} {} crossings {}", w.clock.day() + 1, w.clock.format_hhmm(), w.level_crossings().len());
    let mut max_closed: HashMap<usize, f32> = HashMap::new();
    let mut dumped: Vec<usize> = Vec::new();
    let mut held_since: HashMap<String, u64> = HashMap::new();
    let mut max_train: f32 = 0.0;
    let mut long_closures = 0u32;
    let mut long_holds = 0u32;
    let held0: u32 = w.level_crossings().iter().map(|c| c.trains_held).sum();
    let mut tick_ms: Vec<f32> = Vec::new();
    let mut stand_downs = 0u32;
    while w.clock.tick < end {
        let t0 = std::time::Instant::now();
        w.tick(&mut minds);
        tick_ms.push(t0.elapsed().as_secs_f32() * 1000.0);
        // (By name: the safety net's event is not on main.)
        for e in w.drain_events() {
            let d = format!("{e:?}");
            if d.starts_with("CrossingCleared") {
                stand_downs += 1;
                println!("day {} {} {}", w.clock.day() + 1, w.clock.format_hhmm(), &d[..d.len().min(400)]);
            }
        }
        let t = w.clock.tick;
        for (k, c) in w.level_crossings().iter().enumerate() {
            let s = if c.shut() { c.closure_seconds } else { 0.0 };
            let m = max_closed.entry(k).or_default();
            if s > LIMIT_S && *m <= LIMIT_S {
                long_closures += 1;
                println!("day {} {} crossing {k} shut past {LIMIT_S} s", w.clock.day() + 1, w.clock.format_hhmm());
            }
            *m = m.max(s);
            if s > LIMIT_S && !dumped.contains(&k) {
                dumped.push(k);
                dump(&w, k);
            }
        }
        let waiting: Vec<String> = w.level_crossings.trains_waiting.iter().map(|id| format!("{id:?}")).collect();
        held_since.retain(|id, _| waiting.contains(id));
        for id in waiting {
            let since = *held_since.entry(id.clone()).or_insert(t);
            let secs = (t - since) as f32 * 60.0;
            if secs > LIMIT_S && max_train <= LIMIT_S {
                long_holds += 1;
                // What holds it: the crossings near its head.
                if let Some((tid, tr)) = w.rail.trains.iter().find(|(x, _)| format!("{x:?}") == id) {
                    let head = tr.head();
                    println!(
                        "day {} {} train {tid:?} {:?} held {secs:.0} s at ({:.0},{:.0}) s {:.0} v {:.1} held-flag {} dwell {:.0} next_stop {} of {} length {:.0}",
                        w.clock.day() + 1, w.clock.format_hhmm(), tr.kind, head.x, head.y, tr.s, tr.v, tr.held, tr.dwell, tr.next_stop, tr.stops.len(), tr.length()
                    );
                    for (k, c) in w.level_crossings().iter().enumerate() {
                        if c.pos.distance(head) < 60.0 {
                            println!("    crossing {k} phase {} eta {:?} occupied {} closure {:.0}", c.phase.label(), c.eta, c.occupied, c.closure_seconds);
                            dump(&w, k);
                        }
                    }
                }
            }
            max_train = max_train.max(secs);
        }
    }
    let held1: u32 = w.level_crossings().iter().map(|c| c.trains_held).sum();
    let mut worst: Vec<(usize, f32)> = max_closed.into_iter().collect();
    worst.sort_by(|a, b| b.1.total_cmp(&a.1));
    tick_ms.sort_by(|a, b| a.total_cmp(b));
    let mean = tick_ms.iter().sum::<f32>() / tick_ms.len().max(1) as f32;
    println!(
        "end day {} {} pop {} treasury {:.0} | trains held at a crossing {} times, longest {:.0} s, past limit {} | crossings shut past limit {} | worst closures {:?} | safety net {} | tick ms mean {:.1} p95 {:.1} max {:.1}",
        w.clock.day() + 1,
        w.clock.format_hhmm(),
        w.citizens.len(),
        w.economy.treasury,
        held1 - held0,
        max_train,
        long_holds,
        long_closures,
        worst.iter().take(4).map(|(k, s)| (*k, s.round())).collect::<Vec<_>>(),
        stand_downs,
        mean,
        tick_ms.get(tick_ms.len() * 95 / 100).copied().unwrap_or(0.0),
        tick_ms.last().copied().unwrap_or(0.0)
    );
}
