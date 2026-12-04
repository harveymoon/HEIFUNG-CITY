//! [r27-walkjam] Where do walkers and riders stand in lines, and why?
//! Runs a saved city headless and, every tick, follows everyone on foot or
//! on a bike (`Activity::Traveling`): who stood still (moved < 0.3 m), for
//! how long, where (40 m cells), and at sample times the head of each queue
//! (the first one standing with nobody standing just ahead) and why it
//! stands. At the end: standing minutes, trips that never finished, walk
//! time per km, mode shares, crowds, mood, population, treasury, tick time.
//! `cargo run --profile fast -p nd_sim --example walkjam_probe -- <save.ron> [minutes] [sample_every]`

use glam::Vec2;
use nd_minds::RuleBasedMind;
use nd_sim::citizens::{Activity, CitizenId, TravelMode};
use nd_sim::World;
use std::collections::{BTreeMap, HashMap};
use std::time::Instant;

fn pct(v: &mut [f32], p: usize) -> f32 {
    if v.is_empty() {
        return 0.0;
    }
    v.sort_by(|a, b| a.total_cmp(b));
    v[(v.len() * p / 100).min(v.len() - 1)]
}

#[derive(Default, Clone)]
struct Trip {
    start: u64,
    from: Vec2,
    len: f32,
    stood: u32,
    streak: u32,
    mode: u8,
}

fn on_foot(c: &nd_sim::citizens::Citizen) -> Option<u8> {
    match (&c.activity, c.mode) {
        (Activity::Traveling { .. }, TravelMode::Walk) => Some(0),
        (Activity::Traveling { .. }, TravelMode::Bike) => Some(1),
        _ => None,
    }
}

fn why(w: &World, id: CitizenId) -> String {
    let c = &w.citizens[id];
    let Activity::Traveling { path, idx, .. } = &c.activity else { return "?".into() };
    let next = path.get(*idx).copied();
    let prev = if *idx > 0 { path.get(*idx - 1).copied() } else { None };
    let mut s = String::new();
    let level_next = next.map_or(0.0, |p| w.walk.level_at_node(p));
    let level_prev = prev.map_or(0.0, |p| w.walk.level_at_node(p));
    s += &format!("idx {}/{} next {:?} d {:.1} lv {:.1}->{:.1}", idx, path.len(), next.map(|p| (p.x.round(), p.y.round())), next.map_or(-1.0, |p| p.distance(c.pos)), level_prev, level_next);
    if let (Some(a), Some(b)) = (prev, next) {
        if let Some(cr) = w.walk.crossing_between(a, b) {
            let x = &w.walk.crossings[cr as usize];
            s += &format!(" leg-cross#{cr} {:?} closed {} shut {} bridged {} sig {:?}", x.kind, x.closed, x.shut, x.bridged, w.peds.crossings.get(cr as usize).and_then(|i| i.signal));
        }
        if let Some(k) = w.walk.footbridge_deck(a, b) {
            s += &format!(" deck#{k}");
        }
        // Is the leg still in the walk graph?
        let near = |p: Vec2| w.walk.nearest(p, 5.0).map_or(-1.0, |n| w.walk.nodes[n as usize].pos.distance(p));
        s += &format!(" nodes {:.1}/{:.1}", near(a), near(b));
    }
    if c.mode == TravelMode::Walk {
        if let Some(wk) = w.peds.walkers.get(&id) {
            s += &format!(" | W base {:?} side {:.2} room ({:.1},{:.1}) waiting {:?} crossing {:?}", (wk.base.x.round(), wk.base.y.round()), wk.side, wk.room.0, wk.room.1, wk.waiting.map(|(c, i, t)| (c, i, w.clock.tick - t)), wk.crossing);
            if let Some((cr, _, _)) = wk.waiting {
                let x = &w.walk.crossings[cr as usize];
                s += &format!(" wait-cross {:?} closed {} shut {} sig {:?}", x.kind, x.closed, x.shut, w.peds.crossings.get(cr as usize).and_then(|i| i.signal));
                s += &format!(" why(gap,drv_wait,held) {:?}", w.crossing_wait_why(cr));
                if let Some(info) = w.peds.crossings.get(cr as usize) {
                    for &(l, at) in &info.lanes {
                        let lane = &w.traffic.net.lanes[l as usize];
                        let cars: Vec<String> = lane.cars.iter().filter_map(|&cid| w.traffic.cars.get(cid).map(|car| (cid, car))).filter(|(_, car)| (car.s - at).abs() < 60.0).map(|(cid, car)| format!("s{:.0} v{:.1} st{:.0} {:?}", car.s - at, car.v, car.stalled, w.traffic.stop_reason(cid))).collect();
                        s += &format!(" [lane {l} len {:.0} at {:.0} cars {:?}]", lane.length, at, cars);
                        for &pl in &lane.prev {
                            let pln = &w.traffic.net.lanes[pl as usize];
                            let cars: Vec<String> = pln.cars.iter().filter_map(|&cid| w.traffic.cars.get(cid).map(|car| (cid, car))).filter(|(_, car)| pln.length - car.s < 40.0).map(|(cid, car)| format!("to-end {:.0} v{:.1} st{:.0} {:?}", pln.length - car.s, car.v, car.stalled, w.traffic.stop_reason(cid))).collect();
                            s += &format!(" (prev {pl} cars {:?})", cars);
                        }
                    }
                }
            }
        } else {
            s += " | no walker state";
        }
    } else if let Some(r) = w.peds.riders.get(&id) {
        if let Some((cr, _)) = r.waiting {
            let x = &w.walk.crossings[cr as usize];
            let sig = w.peds.crossings.get(cr as usize).and_then(|i| i.signal);
            let inter = sig.and_then(|(k, _)| w.traffic.net.intersections.get(k as usize));
            s += &format!(" | rwait-cross#{cr} {:?} closed {} seg {:?} node {:?} mid ({:.0},{:.0}) sig {:?} walk {:?} phase {:?} phases {:?} occ {}", x.kind, x.closed, x.segment, x.node, x.mid.x, x.mid.y, sig, sig.map(|(k, ap)| w.traffic.peds.walk_shown(k as usize, ap as usize)), inter.map(|i| i.phase), inter.map(|i| i.phases.clone()), w.peds.occupants.iter().filter(|o| o.0 == cr).count());
        }
        for (k, x) in w.walk.crossings.iter().enumerate() {
            if x.mid.distance(c.pos) < 30.0 {
                let (a, b) = (w.walk.nodes[x.a as usize].pos, w.walk.nodes[x.b as usize].pos);
                let geo = next.map(|t| {
                    let dir = (t - c.pos).normalize_or_zero();
                    let (s0, s1) = w.roads.segment_points(x.segment);
                    let along = dir.dot((s1 - s0).normalize_or_zero()).abs();
                    let to_mid = x.mid - c.pos;
                    let t_mid = to_mid.dot(dir);
                    let hw = w.roads.segment(x.segment).half_width();
                    format!("along {along:.2} t_mid {t_mid:.1} off {:.1} hw {hw:.1} entry {:.1} seglen {:.0}", to_mid.perp_dot(dir), t_mid - hw, s0.distance(s1))
                }).unwrap_or_default();
                s += &format!(" [near#{k} {:?} seg {:?} a ({:.0},{:.0}) b ({:.0},{:.0}) closed {} occ {} {geo} why {:?}]", x.kind, x.segment, a.x, a.y, b.x, b.y, x.closed, w.peds.occupants.iter().filter(|o| o.0 == k as u32).count(), w.crossing_wait_why(k as u32));
            }
        }
        s += &format!(" | R waiting {:?} held {} queue {} lane {} held_by {:?} lvl {:.1}", r.waiting.map(|(c, t)| (c, w.clock.tick - t)), r.held, r.queue, r.lane, w.peds.held_by.get(&id), w.walk.level_at_node(c.pos));
    }
    s
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let minutes: u64 = args.get(2).and_then(|s| s.parse().ok()).unwrap_or(1440);
    let sample: u64 = args.get(3).and_then(|s| s.parse().ok()).unwrap_or(240);
    let detail = std::env::var("WJ_DETAIL").ok().and_then(|s| s.parse::<usize>().ok()).unwrap_or(6);
    let t0 = Instant::now();
    let mut w = World::read_save(&args[1]).expect("load");
    println!("loaded in {:.1}s: day {} {:02}:{:02}; pop {}; treasury {:.0}", t0.elapsed().as_secs_f32(), w.clock.day(), w.clock.hour(), w.clock.minute(), w.citizens.len(), w.economy.treasury);
    let mut m = RuleBasedMind::default();
    let mut trips: HashMap<CitizenId, Trip> = HashMap::new();
    let mut walk_kmmin: Vec<f32> = Vec::new();
    let (mut walk_done, mut bike_done) = (0u32, 0u32);
    let mut stood_minutes = [0u64; 2];
    let mut long_streaks = 0u32; // streaks of 15+ min that ended
    let mut max_streak = 0u32;
    let mut big_cells_ticks = 0u64;
    let mut big_cells_max = 0usize;
    let mut hours: BTreeMap<u64, (u32, u32, u32, usize)> = BTreeMap::new();
    let mut tick_ms: Vec<f32> = Vec::new();
    let start_tick = w.clock.tick;
    let (mut walk_ticks, mut walk_slowed) = (0u64, 0u64);
    // Trips of every mode that ended (commute.mode went from Some to None).
    let mut under_way: HashMap<CitizenId, nd_sim::citizens::TripMode> = HashMap::new();
    let mut ended = [0u32; 9];
    let pain = |w: &World| -> [f32; 2] {
        let mut out = [0.0; 2];
        for (k, o) in out.iter_mut().enumerate() {
            let v: Vec<f32> = w.citizens.values().filter(|c| c.commute.trips[k] > 0.05).map(|c| c.commute.pain[k]).collect();
            *o = v.iter().sum::<f32>() / v.len().max(1) as f32;
        }
        out
    };
    let pain0 = pain(&w);
    let mood0: f32 = w.citizens.values().map(|c| c.mood).sum::<f32>() / w.citizens.len().max(1) as f32;
    // WJ_TRACE_AT=x,y,from[,bike];x,y,from...: follow the one on foot (or a bike) nearest.
    let trace_at: Vec<(f32, f32, u64, i32)> = std::env::var("WJ_TRACE_AT").ok().map(|s| {
        s.split(';').filter_map(|t| {
            let v: Vec<f32> = t.split(',').filter_map(|x| x.parse().ok()).collect();
            (v.len() >= 3).then(|| (v[0], v[1], v[2] as u64, v.get(3).map_or(-1, |m| *m as i32)))
        }).collect()
    }).unwrap_or_default();
    let mut traced: Vec<Option<CitizenId>> = vec![None; trace_at.len()];
    for n in 0..minutes {
        for (k, &(x, y, from, want)) in trace_at.iter().enumerate() {
            if n == from {
                traced[k] = w.citizens.iter().filter(|(_, c)| on_foot(c).is_some_and(|m| want < 0 || m as i32 == want)).min_by(|a, b| a.1.pos.distance(Vec2::new(x, y)).total_cmp(&b.1.pos.distance(Vec2::new(x, y)))).map(|(id, _)| id);
            }
            if let Some(id) = traced[k].filter(|_| n < from + 25) {
                if w.citizens.get(id).is_some_and(|c| on_foot(c).is_some()) {
                    let c = &w.citizens[id];
                    println!("TRACE{k} n {n} {:?} pos ({:.2},{:.2}) | {}", id, c.pos.x, c.pos.y, why(&w, id));
                }
            }
        }
        let t = Instant::now();
        w.tick(&mut m);
        tick_ms.push(t.elapsed().as_secs_f32() * 1000.0);
        w.events.clear();
        let tick = w.clock.tick;
        let mut cells: HashMap<(i32, i32), u32> = HashMap::new();
        let (mut trav, mut standing, mut standing10) = (0u32, 0u32, 0u32);
        let mut seen: Vec<CitizenId> = Vec::new();
        for (id, c) in w.citizens.iter() {
            let Some(mode) = on_foot(c) else { continue };
            seen.push(id);
            trav += 1;
            *cells.entry(((c.pos.x / 40.0).floor() as i32, (c.pos.y / 40.0).floor() as i32)).or_default() += 1;
            let tr = trips.entry(id).or_insert_with(|| Trip { start: tick, from: c.prev_pos, mode, ..Default::default() });
            tr.mode = mode;
            let moved = c.pos.distance(c.prev_pos);
            if moved < 400.0 {
                tr.len += moved;
            }
            if mode == 0 && moved >= 0.3 && moved < 400.0 {
                walk_ticks += 1;
                if moved < w.config.walk_speed * 0.6 {
                    walk_slowed += 1;
                }
            }
            if moved < 0.3 {
                standing += 1;
                tr.stood += 1;
                tr.streak += 1;
                stood_minutes[mode as usize] += 1;
                if tr.streak >= 10 {
                    standing10 += 1;
                }
            } else {
                if tr.streak >= 15 {
                    long_streaks += 1;
                }
                max_streak = max_streak.max(tr.streak);
                tr.streak = 0;
            }
        }
        for (id, c) in w.citizens.iter() {
            match c.commute.mode {
                Some(m) => {
                    under_way.insert(id, m);
                }
                None => {
                    if let Some(m) = under_way.remove(&id) {
                        ended[m.index()] += 1;
                    }
                }
            }
        }
        // Trips that ended this tick.
        let gone: Vec<CitizenId> = trips.keys().copied().filter(|id| w.citizens.get(*id).is_none_or(|c| on_foot(c).is_none())).collect();
        for id in gone {
            let tr = trips.remove(&id).unwrap();
            max_streak = max_streak.max(tr.streak);
            if tr.start == start_tick + 1 {
                continue; // under way at the load
            }
            let mins = (tick - tr.start) as f32;
            if tr.mode == 0 {
                walk_done += 1;
                if tr.len > 200.0 {
                    walk_kmmin.push(mins / (tr.len / 1000.0));
                }
            } else {
                bike_done += 1;
            }
        }
        let big = cells.values().filter(|&&v| v > 50).count();
        big_cells_ticks += big as u64;
        big_cells_max = big_cells_max.max(big);
        let h = hours.entry(tick / 60).or_default();
        h.0 = h.0.max(trav);
        h.1 = h.1.max(standing);
        h.2 = h.2.max(standing10);
        h.3 = h.3.max(big);
        if sample > 0 && (n + 1) % sample == 0 {
            println!("\n== day {} {:02}:{:02}: on foot/bike {trav}, standing {standing}, standing 10+ min {standing10}, cells>50 {big}", w.clock.day(), w.clock.hour(), w.clock.minute());
            let mut top: Vec<_> = cells.iter().filter(|(_, &v)| v > 30).collect();
            top.sort_by_key(|(k, &v)| (std::cmp::Reverse(v), **k));
            for (&(cx, cy), &v) in top.iter().take(8) {
                let mut k = [0u32; 4];
                let (mut slow, mut sum_moved, mut bike_off) = (0u32, 0.0f32, 0u32);
                for &id in &seen {
                    let c = &w.citizens[id];
                    if ((c.pos.x / 40.0).floor() as i32, (c.pos.y / 40.0).floor() as i32) == (cx, cy) {
                        let moved = c.pos.distance(c.prev_pos);
                        let st = moved < 0.3;
                        k[(c.mode == TravelMode::Bike) as usize * 2 + st as usize] += 1;
                        if c.mode == TravelMode::Bike {
                            if let Some((sid, _, q)) = w.roads.nearest_street(c.pos) {
                                if q.distance(c.pos) > w.roads.segment(sid).half_width() + 0.2 {
                                    bike_off += 1;
                                }
                            }
                        }
                        if c.mode == TravelMode::Walk && !st {
                            sum_moved += moved;
                            if moved < w.config.walk_speed * 0.6 {
                                slow += 1;
                            }
                        }
                    }
                }
                println!("  cell ({},{}) {v}: walk moving {} (mean {:.1} m/tick of {:.1}, slowed <60% {slow}) standing {}, bike moving {} standing {} (off the carriageway {bike_off})", cx * 40, cy * 40, k[0], sum_moved / k[0].max(1) as f32, w.config.walk_speed, k[1], k[2], k[3]);
            }
            // Crossings with many on them: who.
            {
                let mut by: BTreeMap<u32, Vec<CitizenId>> = BTreeMap::new();
                for &(cr, id) in &w.peds.occupants {
                    by.entry(cr).or_default().push(id);
                }
                for (cr, ids) in by.iter().filter(|(_, v)| v.len() > 15) {
                    let x = &w.walk.crossings[*cr as usize];
                    let (mut walk_on, mut walk_wait, mut bike, mut moving) = (0, 0, 0, 0);
                    for &id in ids {
                        let c = &w.citizens[id];
                        if c.pos.distance(c.prev_pos) > 0.3 {
                            moving += 1;
                        }
                        if c.mode == TravelMode::Bike {
                            bike += 1;
                        } else if w.peds.walkers.get(&id).is_some_and(|wk| wk.waiting.is_some()) {
                            walk_wait += 1;
                        } else {
                            walk_on += 1;
                        }
                    }
                    println!("  crossing #{cr} {:?} closed {} mid ({:.0},{:.0}): {} occupants (walk on {walk_on}, walk waiting {walk_wait}, bikes {bike}, moving {moving}) why {:?}", x.kind, x.closed, x.mid.x, x.mid.y, ids.len(), w.crossing_wait_why(*cr));
                    if let Some(&id) = ids.iter().find(|&&id| w.citizens[id].mode == TravelMode::Bike) {
                        println!("     a bike: {:?} at ({:.1},{:.1}) {}", id, w.citizens[id].pos.x, w.citizens[id].pos.y, why(&w, id));
                    }
                    if let Some(&id) = ids.iter().find(|&&id| w.citizens[id].mode == TravelMode::Walk) {
                        println!("     a walker: {:?} at ({:.1},{:.1}) {}", id, w.citizens[id].pos.x, w.citizens[id].pos.y, why(&w, id));
                    }
                }
            }
            // Heads of queues: standing travellers with nobody standing
            // within 1.3 m ahead of them on their way.
            let standing_ids: Vec<CitizenId> = seen.iter().copied().filter(|&id| trips.get(&id).is_some_and(|t| t.streak >= 3)).collect();
            let mut grid: HashMap<(i32, i32), Vec<CitizenId>> = HashMap::new();
            for &id in &standing_ids {
                let p = w.citizens[id].pos;
                grid.entry(((p.x / 2.0).floor() as i32, (p.y / 2.0).floor() as i32)).or_default().push(id);
            }
            let ahead_of = |id: CitizenId| -> Option<CitizenId> {
                let c = &w.citizens[id];
                let dir = Vec2::from_angle(c.heading);
                let (gx, gy) = ((c.pos.x / 2.0).floor() as i32, (c.pos.y / 2.0).floor() as i32);
                let mut best: Option<(f32, CitizenId)> = None;
                for dx in -1..=1 {
                    for dy in -1..=1 {
                        for &o in grid.get(&(gx + dx, gy + dy)).into_iter().flatten() {
                            if o == id {
                                continue;
                            }
                            let r = w.citizens[o].pos - c.pos;
                            let along = r.dot(dir);
                            let lat = r.perp_dot(dir).abs();
                            if along > 0.05 && along < 1.6 && lat < 1.0 && best.is_none_or(|b| along < b.0) {
                                best = Some((along, o));
                            }
                        }
                    }
                }
                best.map(|b| b.1)
            };
            let mut head_of: HashMap<CitizenId, u32> = HashMap::new();
            for &id in &standing_ids {
                let mut cur = id;
                for _ in 0..400 {
                    match ahead_of(cur) {
                        Some(o) if o != id => cur = o,
                        _ => break,
                    }
                }
                *head_of.entry(cur).or_default() += 1;
            }
            let mut heads: Vec<_> = head_of.into_iter().collect();
            heads.sort_by_key(|&(id, n)| (std::cmp::Reverse(n), id));
            println!("  standing 3+ min: {}; queue heads: {}", standing_ids.len(), heads.len());
            for &(id, n) in heads.iter().take(detail) {
                let c = &w.citizens[id];
                let tr = &trips[&id];
                println!("  HEAD of {n}: {:?} {} at ({:.0},{:.0}) standing {} min, trip {} min | {}", id, if c.mode == TravelMode::Bike { "BIKE" } else { "walk" }, c.pos.x, c.pos.y, tr.streak, tick - tr.start, why(&w, id));
                // A rider: follow who holds it up to the end.
                let mut cur = id;
                let mut k = 0;
                while let Some(&o) = w.peds.held_by.get(&cur) {
                    k += 1;
                    if k > 300 || o == id {
                        println!("      (held_by loop/long after {k})");
                        break;
                    }
                    cur = o;
                }
                if cur != id {
                    let oc = &w.citizens[cur];
                    println!("      held-by chain {k} -> {:?} at ({:.1},{:.1}) moved {:.2} streak {:?} | {}", cur, oc.pos.x, oc.pos.y, oc.pos.distance(oc.prev_pos), trips.get(&cur).map(|t| t.streak), why(&w, cur));
                }
            }
            // And a few in the biggest cell.
            if let Some((&(cx, cy), _)) = top.first() {
                let mut k = 0;
                for &id in &standing_ids {
                    let p = w.citizens[id].pos;
                    if (p.x / 40.0).floor() as i32 == cx && (p.y / 40.0).floor() as i32 == cy && k < detail {
                        k += 1;
                        println!("    in top cell: {:?} {} at ({:.1},{:.1}) hd {:.2} ahead {:?} | {}", id, if w.citizens[id].mode == TravelMode::Bike { "BIKE" } else { "walk" }, p.x, p.y, w.citizens[id].heading, ahead_of(id), why(&w, id));
                    }
                }
            }
        }
    }
    let unfinished = trips.values().filter(|t| t.start != start_tick + 1).count();
    let stuck_long = trips.values().filter(|t| w.clock.tick - t.start > 180).count();
    let mood1: f32 = w.citizens.values().map(|c| c.mood).sum::<f32>() / w.citizens.len().max(1) as f32;
    println!("\n== summary over {minutes} min (day {} {:02}:{:02})", w.clock.day(), w.clock.hour(), w.clock.minute());
    println!("hour: max travellers on foot/bike, standing, standing 10+, cells>50");
    for (h, v) in &hours {
        println!("  {:02}h {:?}", h % 24, v);
    }
    let walk_share = walk_done as f32 / (walk_done + bike_done).max(1) as f32;
    println!("trips finished: walk {walk_done} bike {bike_done} (walk share of foot+bike {:.2})", walk_share);
    println!("standing person-minutes: walk {} bike {}; long stands (15+ min) ended {long_streaks}; longest {max_streak} min", stood_minutes[0], stood_minutes[1]);
    println!("still under way at end: {unfinished}; under way 3h+: {stuck_long}");
    println!("walk min/km median {:.1} p90 {:.1} (n {})", pct(&mut walk_kmmin.clone(), 50), pct(&mut walk_kmmin, 90), walk_done);
    println!("walker-minutes moving {walk_ticks}, slowed below 60% of the walk speed {walk_slowed} ({:.1}%)", walk_slowed as f32 * 100.0 / walk_ticks.max(1) as f32);
    println!("cells>50 tick-sum {big_cells_ticks}, max at once {big_cells_max}");
    println!("mood {:.3} -> {:.3}; travel pain (mean, people with recent trips) walk {:.2} -> {:.2}, bike {:.2} -> {:.2}", mood0, mood1, pain0[0], pain(&w)[0], pain0[1], pain(&w)[1]);
    let all: u32 = ended.iter().sum();
    println!("trips ended, all modes {all}: {}", nd_sim::citizens::TripMode::ALL.iter().map(|m| format!("{} {:.1}%", m.key(), ended[m.index()] as f32 * 100.0 / all.max(1) as f32)).collect::<Vec<_>>().join(", "));
    println!("pop {} treasury {:.0}", w.citizens.len(), w.economy.treasury);
    println!("tick ms median {:.1} p90 {:.1}", pct(&mut tick_ms.clone(), 50), pct(&mut tick_ms, 90));
    println!("replans {} jay give-ups {}", w.peds.replans_total, w.peds.jay_give_ups_total);
}
