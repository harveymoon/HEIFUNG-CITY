//! Crossings census on a save, over `hours` (default 48): how walkers and
//! riders cross streets and what that costs the cars. Uses only public
//! state that existed before the r27-crossings rules, so the same file
//! measures a build of main and a build of the branch.
//!
//! Prints: cyclist red lights run, jaywalks, stuck walkers (stands of 15+
//! minutes at a kerb, stuck replans), near misses and people hit; car
//! give-way time (vehicle-seconds standing with `Wait::Yield`) and the
//! share of it for people (on a crossing or in the road), split by how far
//! the nearest person was from where the car's lane crosses; private car
//! mean speed, car trip time, car share of trips begun; walk detours
//! (route length over straight distance, per walk begun); riders standing
//! inside a junction box (flag 19); crashes; people, treasury, tick time.
//! Close passes: a vehicle at 3 m/s or more whose body passes within
//! 1.2 m of a person out on a crossing, counted from positions alone (the
//! same measure for any build, whatever the game counts as a near miss).
//!
//! `ND_SPOT=x,y` also lists, every 20 minutes from 17:00 to 20:00, the
//! riders standing within 40 m of that point and why (the crossing they
//! wait at, its kind and light, how far they are from the junction's
//! middle), and the cars held there for people.
//!
//! cargo run --profile fast -p nd_sim --example crossings_probe -- save.ron [hours]

use nd_sim::citizens::{Activity, CitizenId, TravelMode, TripMode};
use nd_sim::traffic::{StopReason, Wait};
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

/// The riders standing near `at` and the cars held for people there.
/// [final pass] Where a rear-end at `at` happened: the lane of the wrecks
/// there, the one furthest along it (the car run into).
fn rear_end_place(w: &World, at: glam::Vec2) -> &'static str {
    let Some(c) = w.traffic.cars.values().filter(|c| c.crashed() && c.pos.distance(at) < 8.0).max_by(|a, b| a.s.total_cmp(&b.s)) else { return "unknown" };
    let Some(&l) = c.route.get(c.idx) else { return "unknown" };
    let lane = &w.traffic.net.lanes[l as usize];
    if lane.is_connector() {
        return "in a junction";
    }
    let inter = w.traffic.net.node_intersection.get(lane.end_node.0 as usize).and_then(|&k| w.traffic.net.intersections.get(k)).filter(|i| i.signalized);
    let Some(inter) = inter else { return if lane.length - c.s < 60.0 { "within 60 m of an unsignalled junction" } else { "elsewhere" } };
    if lane.length - c.s > 60.0 {
        return "elsewhere";
    }
    let boxed = w.traffic.peds.stop_lines.get(&w.traffic.net).and_then(|m| m.get(&l)).is_some_and(|&s| s < lane.length - 3.0);
    match (boxed, inter.ext > 0.0) {
        (true, true) => "up to a light: advanced stop line, green stretched for riders",
        (true, false) => "up to a light: advanced stop line",
        (false, true) => "up to a light: green stretched for riders",
        (false, false) => "up to a light",
    }
}

fn spot(w: &World, at: glam::Vec2) {
    println!("  spot ({:.0},{:.0}) d{} {:02}:{:02}", at.x, at.y, w.clock.day(), w.clock.hour(), w.clock.minute_of_day() % 60);
    let node = (0..w.roads.nodes.len()).map(|i| nd_sim::roads::NodeId(i as u32)).filter(|&n| w.roads.street_degree(n) >= 3).min_by(|a, b| w.roads.node(*a).pos.distance(at).total_cmp(&w.roads.node(*b).pos.distance(at)));
    let centre = node.map_or(at, |n| w.roads.node(n).pos);
    let radius = node.map_or(0.0, |n| w.roads.streets_at(n).map(|s| w.roads.segment(s).half_width()).fold(0.0f32, f32::max));
    let mut lines: Vec<String> = Vec::new();
    for (id, c) in w.citizens.iter() {
        if c.mode != TravelMode::Bike || !c.activity.is_traveling() || c.pos.distance(at) > 40.0 || c.pos.distance(c.prev_pos) > 0.05 {
            continue;
        }
        let r = w.peds.riders.get(&id);
        let why = match r.and_then(|r| r.waiting) {
            Some((cr, since)) if cr & nd_sim::pedestrians::RIDER_CORE_STOP != 0 => format!("at the core edge of node {} waited {}", cr & !nd_sim::pedestrians::RIDER_CORE_STOP, w.clock.tick - since),
            Some((cr, since)) => {
                let x = &w.walk.crossings[cr as usize];
                let info = w.peds.crossings.get(cr as usize);
                let (s0, s1) = w.roads.segment_points(x.segment);
                let along = glam::Vec2::from_angle(c.heading).dot((s1 - s0).normalize_or_zero()).abs();
                format!("cr {cr} {:?} sig {:?} along {along:.2} mid ({:.0},{:.0}) waited {}", x.kind, info.and_then(|i| i.signal), x.mid.x, x.mid.y, w.clock.tick - since)
            }
            None => format!("queue {} held {} by {:?}", r.map_or(0, |r| r.queue), r.map_or(0, |r| r.held), w.peds.held_by.get(&id).map(|o| w.citizens.get(*o).map(|c| (c.pos.x.round(), c.pos.y.round())))),
        };
        let why = format!("{why}{}", if r.is_some_and(|r| r.box_wait.is_some()) { " BOXWAIT" } else { "" });
        let inside = c.pos.distance(centre) < radius;
        lines.push(format!("    rider ({:.1},{:.1}) {:.1} m from the junction middle{} heading {:.2}: {why}", c.pos.x, c.pos.y, c.pos.distance(centre), if inside { " INSIDE" } else { "" }, c.heading));
    }
    lines.sort();
    println!("   {} riders standing (junction r {radius:.1} at ({:.0},{:.0}))", lines.len(), centre.x, centre.y);
    // [third fix pass] The lights of the junctions near: each approach's
    // street (heading out of the junction) and whether it has the green to
    // go straight or right now.
    for i in 0..w.roads.nodes.len() {
        let n = nd_sim::roads::NodeId(i as u32);
        if w.roads.street_degree(n) < 3 || w.roads.node(n).pos.distance(at) > 40.0 {
            continue;
        }
        let Some(&k) = w.traffic.net.node_intersection.get(i) else { continue };
        let Some(inter) = w.traffic.net.intersections.get(k).filter(|x| x.signalized) else { continue };
        let at_n = w.roads.node(n).pos;
        let arms: Vec<String> = inter
            .arms
            .iter()
            .enumerate()
            .map(|(ap, &sid)| {
                let sg = w.roads.segment(sid);
                let o = if sg.a == n { sg.b } else { sg.a };
                let out = (w.roads.node(o).pos - at_n).normalize_or_zero();
                let green = inter.connectors.iter().any(|&(l, a)| a == ap && w.traffic.net.lanes[l as usize].turn >= 0 && w.traffic.net.lanes[l as usize].green);
                format!("ap{ap} out {:.2} {}", out.y.atan2(out.x), if green { "GREEN" } else { "red" })
            })
            .collect();
        println!("    lights at node {i} ({:.0},{:.0}): phase {} of {:?} timer {:.1}: {}", at_n.x, at_n.y, inter.phase, inter.phases, inter.timer, arms.join(", "));
    }
    // [r29-cycling] The crosswalks round it.
    if w.clock.minute_of_day() == 17 * 60 {
        for (k, x) in w.walk.crossings.iter().enumerate() {
            if x.mid.distance(at) < 45.0 {
                let (a, b) = (w.walk.nodes[x.a as usize].pos, w.walk.nodes[x.b as usize].pos);
                println!("    crossing {k} {:?} closed {} node {:?} mid ({:.1},{:.1}) a ({:.1},{:.1}) b ({:.1},{:.1}) signal {:?}", x.kind, x.closed, x.node.map(|n| (n.0, w.roads.node(n).pos)), x.mid.x, x.mid.y, a.x, a.y, b.x, b.y, w.peds.crossings.get(k).and_then(|i| i.signal));
            }
        }
    }
    for l in lines.iter().take(80) {
        println!("{l}");
    }
    if std::env::var("ND_SPOT_PATHS").is_ok() {
        for n in 0..w.roads.nodes.len() {
            let nn = nd_sim::roads::NodeId(n as u32);
            if w.roads.node(nn).pos.distance(at) < 40.0 {
                let segs: Vec<String> = w.roads.neighbors(nn).map(|(o, s)| format!("seg {} to ({:.0},{:.0}) hw {:.1} street {} fwd {} bwd {}", s.0, w.roads.node(o).pos.x, w.roads.node(o).pos.y, w.roads.segment(s).half_width(), w.roads.segment(s).is_street(), w.roads.segment(s).lanes_fwd, w.roads.segment(s).lanes_bwd)).collect();
                println!("    node {n} ({:.1},{:.1}): {}", w.roads.node(nn).pos.x, w.roads.node(nn).pos.y, segs.join("; "));
            }
        }
        let mut k = 0;
        for (id, c) in w.citizens.iter() {
            if c.mode != TravelMode::Bike || c.pos.distance(at) > 30.0 || k > 12 {
                continue;
            }
            let Some(r) = w.peds.riders.get(&id) else { continue };
            if !r.waiting.is_some_and(|x| x.0 & nd_sim::pedestrians::RIDER_CORE_STOP != 0) {
                continue;
            }
            if let Activity::Traveling { path, idx, .. } = &c.activity {
                k += 1;
                let pts: Vec<String> = path[idx.saturating_sub(1)..(*idx + 8).min(path.len())].iter().map(|p| format!("({:.1},{:.1})", p.x, p.y)).collect();
                println!("    path of rider at ({:.1},{:.1}) moved {:.2}: {}", c.pos.x, c.pos.y, c.pos.distance(c.prev_pos), pts.join(" "));
            }
        }
    }
    for (id, c) in w.traffic.cars.iter() {
        if c.pos.distance(at) > 40.0 || c.v > 0.5 {
            continue;
        }
        let r = w.traffic.stop_reason(id);
        if matches!(r, StopReason::Pedestrians { .. } | StopReason::Jaywalker { .. }) {
            println!("    car ({:.1},{:.1}) stalled {:.0}: {:?}", c.pos.x, c.pos.y, c.stalled, r);
        }
    }
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let src = args.get(1).cloned().expect("save path");
    let hours: u64 = args.get(2).and_then(|s| s.parse().ok()).unwrap_or(48);
    let t0 = Instant::now();
    // [r29-cycling] `demo[:seed]`: the demo district, as `fingerprint`.
    let mut w = if let Some(rest) = src.strip_prefix("demo") {
        let seed = rest.strip_prefix(':').and_then(|s| s.parse().ok()).unwrap_or(nd_sim::WorldConfig::default().seed);
        let mut w = World::new(nd_sim::WorldConfig { seed, ..nd_sim::WorldConfig::default() });
        w.drain_events();
        nd_sim::scenarios::demo_district(&mut w);
        w
    } else {
        World::read_save(&src).expect("load")
    };
    // [final pass] `ND_SEED=n`: another run of the same save (the traffic's
    // dice turned by n), to see how much a count varies run to run.
    if let Some(n) = std::env::var("ND_SEED").ok().and_then(|s| s.parse::<u64>().ok()) {
        w.traffic.rng ^= n.wrapping_mul(0x9E37_79B9_7F4A_7C15);
        println!("traffic dice turned by seed {n}");
    }
    println!(
        "loaded {src} in {:.1}s: day {} {:02}:{:02} people {} treasury {:.0}; crossings {} (zebras {}, junction {}, unmarked {}, jay {}, buttons {}, footbridges {})",
        t0.elapsed().as_secs_f32(),
        w.clock.day(),
        w.clock.hour(),
        w.clock.minute_of_day() % 60,
        w.citizens.len(),
        w.economy.treasury,
        w.walk.crossings.len(),
        w.walk.crossings.iter().filter(|c| c.kind == nd_sim::walk::CrossingKind::Zebra && !c.closed).count(),
        w.walk.crossings.iter().filter(|c| c.kind == nd_sim::walk::CrossingKind::Junction && !c.closed).count(),
        w.walk.crossings.iter().filter(|c| c.kind == nd_sim::walk::CrossingKind::Informal && !c.closed).count(),
        w.walk.crossings.iter().filter(|c| c.kind == nd_sim::walk::CrossingKind::Jay && !c.closed).count(),
        w.walk.crossings.iter().filter(|c| c.button).count(),
        w.walk.footbridges.len(),
    );
    let spot_at = std::env::var("ND_SPOT").ok().and_then(|s| {
        let mut it = s.split(',').map(|x| x.trim().parse::<f32>());
        Some(glam::Vec2::new(it.next()?.ok()?, it.next()?.ok()?))
    });
    let (pop0, cash0) = (w.citizens.len(), w.economy.treasury);
    let p0 = (w.peds.red_lights_run_total, w.peds.jaywalks_total, w.peds.near_misses_total, w.peds.collisions_total, w.peds.stuck_steps_total, w.peds.stuck_replans_total);
    let give_ways0 = w.peds.bike_red_give_ways_total;
    let nets0 = (w.peds.box_ring_total, w.peds.box_starve_total);
    // [fourth fix pass] Rider time waiting by why, and the safety nets by
    // junction (branch from the fourth fix pass only).
    let why0 = w.peds.rider_wait_why;
    let nets_by0 = w.peds.box_nets_by_node.clone();
    let dis0 = (w.peds.dismounts_total, w.peds.dismounts_room_total);
    let mut minds = nd_minds::RuleBasedMind::default();
    let start = w.clock.tick;
    let end = start + hours * 60;
    // Junction boxes: (centre, radius) of every node where three or more streets meet.
    let boxes: Vec<(glam::Vec2, f32, u32)> = (0..w.roads.nodes.len())
        .map(|i| nd_sim::roads::NodeId(i as u32))
        .filter(|&n| w.roads.street_degree(n) >= 3)
        .map(|n| (w.roads.node(n).pos, w.roads.streets_at(n).map(|s| w.roads.segment(s).half_width()).fold(0.0f32, f32::max), n.0))
        .collect();
    let mut box_grid: HashMap<(i32, i32), Vec<usize>> = HashMap::new();
    for (i, (p, _, _)) in boxes.iter().enumerate() {
        box_grid.entry(((p.x / 40.0).floor() as i32, (p.y / 40.0).floor() as i32)).or_default().push(i);
    }
    // [r29-cycling] The node of the junction core (within the widest
    // street's half width of the node) `p` stands in, if any.
    let in_box = |p: glam::Vec2| -> Option<u32> {
        let (cx, cy) = ((p.x / 40.0).floor() as i32, (p.y / 40.0).floor() as i32);
        (-1..=1).flat_map(|dx| (-1..=1).map(move |dy| (cx + dx, cy + dy))).find_map(|k| box_grid.get(&k).and_then(|v| v.iter().find(|&&i| boxes[i].0.distance(p) < boxes[i].1).map(|&i| boxes[i].2)))
    };
    // Junction boxes as the game draws them: inside every junction
    // crosswalk of the node (past the stop lines), by node.
    let mut inner: HashMap<u32, (glam::Vec2, f32)> = HashMap::new();
    for c in w.walk.crossings.iter().filter(|c| c.kind == nd_sim::walk::CrossingKind::Junction && !c.closed) {
        let Some(n) = c.node else { continue };
        let at = w.roads.node(n).pos;
        let r = c.mid.distance(at) - 1.5;
        let e = inner.entry(n.0).or_insert((at, f32::INFINITY));
        e.1 = e.1.min(r);
    }
    let mut inner_grid: HashMap<(i32, i32), Vec<(u32, glam::Vec2, f32)>> = HashMap::new();
    for (n, (p, r)) in inner.iter() {
        inner_grid.entry(((p.x / 40.0).floor() as i32, (p.y / 40.0).floor() as i32)).or_default().push((*n, *p, *r));
    }
    // The node of the junction box `p` stands in, if any.
    let in_inner = |p: glam::Vec2| -> Option<u32> {
        let (cx, cy) = ((p.x / 40.0).floor() as i32, (p.y / 40.0).floor() as i32);
        (-1..=1).flat_map(|dx| (-1..=1).map(move |dy| (cx + dx, cy + dy))).find_map(|k| inner_grid.get(&k).and_then(|v| v.iter().find(|&&(_, at, r)| at.distance(p) < r - 0.3).map(|x| x.0)))
    };
    // Where a queue a rider stands in starts: the rider at its head (the
    // `held_by` chain) and what that one waits at.
    let head_of = |w: &World, id: CitizenId, node: u32| -> String {
        let mut at = id;
        for _ in 0..200 {
            match w.peds.held_by.get(&at) {
                Some(&o) if o != id => at = o,
                _ => break,
            }
        }
        let Some((cr, _)) = w.peds.riders.get(&at).and_then(|r| r.waiting) else { return "head not waiting".to_string() };
        if cr & nd_sim::pedestrians::RIDER_CORE_STOP != 0 {
            return format!("head at {} junction's core edge", if cr & !nd_sim::pedestrians::RIDER_CORE_STOP == node { "this" } else { "another" });
        }
        let x = &w.walk.crossings[cr as usize];
        let lit = w.peds.crossings.get(cr as usize).is_some_and(|i| i.signal.is_some());
        let place = match x.node {
            Some(n) if n.0 == node => "this junction",
            Some(_) => "another junction",
            None => "mid-block",
        };
        format!("head at {place}, {:?}{}", x.kind, if lit { " lit" } else { "" })
    };
    let mut inner_why: std::collections::BTreeMap<String, u64> = Default::default();
    let mut inner_by_node: HashMap<u32, (u64, std::collections::BTreeMap<String, u64>)> = HashMap::new();
    let mut yield_s = 0.0f64;
    let mut yield_people: HashMap<&'static str, f64> = HashMap::new();
    let mut red_s = 0.0f64;
    let (mut speed_sum, mut speed_n) = (0.0f64, 0u64);
    let mut tick_ms: Vec<f32> = Vec::new();
    let mut crashes = 0u32;
    let mut last_crash = w.driving.crashes_today;
    let mut total = [0u32; 16];
    let mut last = w.vehicles.stats.trips_today;
    let mut seen_walks: HashSet<(CitizenId, usize, u32)> = HashSet::new();
    let mut detours: Vec<f32> = Vec::new();
    let mut close_passes = 0u64;
    let (mut stands15, mut walker_wait_min, mut rider_wait_min, mut riders_in_box) = (0u64, 0u64, 0u64, 0u64);
    let mut seen_trips: HashSet<(CitizenId, u64)> = HashSet::new();
    // Near misses and people hit by cause (the crossing nearest the
    // incident, from public state on any build), and bike-walker conflicts
    // (a rider moving through a walker on a crossing, from positions).
    let mut seen_inc: HashSet<(u64, CitizenId, bool)> = w.peds.recent.iter().map(|r| (r.tick, r.citizen, r.hurt)).collect();
    let mut by_cause: std::collections::BTreeMap<String, [u32; 2]> = Default::default();
    let mut bike_walker = 0u64;
    let mut bike_walker_red = 0u64;
    let mut car_trip_min: Vec<f32> = Vec::new();
    let mut stands_by: std::collections::BTreeMap<String, u32> = Default::default();
    // Crashes by cause (and drunk), from the crash records.
    let mut seen_crash: HashSet<u32> = w.driving.recent.iter().map(|r| r.id).collect();
    let mut crash_causes: std::collections::BTreeMap<String, u32> = Default::default();
    let mut rear_where: std::collections::BTreeMap<&'static str, u32> = Default::default();
    let mut bike_trip_min: Vec<f32> = Vec::new();
    let mut core_where: std::collections::BTreeMap<&'static str, u64> = Default::default();
    let mut wait_at: std::collections::BTreeMap<String, u64> = Default::default();
    let mut core_edge_by: HashMap<u32, (u64, u64)> = HashMap::new();
    let mut core_why: std::collections::BTreeMap<(&'static str, String), u64> = Default::default();
    let mut unmarked_by_node: HashMap<u32, (u64, std::collections::BTreeMap<String, u64>)> = HashMap::new();
    let mut right_hooks: HashSet<(nd_sim::traffic::CarId, CitizenId)> = HashSet::new();
    let mut right_hook_n = 0u64;
    // Car trips (any with a car leg) and bike trips (a bike and nothing
    // else but walking to and from it), finished.
    let collect = |w: &World, seen: &mut HashSet<_>, mins: &mut Vec<f32>, bikes: &mut Vec<f32>| {
        let bike = nd_sim::travel_log::mode_bit(TripMode::Bike);
        let walk = nd_sim::travel_log::mode_bit(TripMode::Walk);
        for (id, _) in w.citizens.iter() {
            for t in w.travel.trips(id) {
                if t.depart < start || !t.done || !seen.insert((id, t.depart)) {
                    continue;
                }
                if t.events & nd_sim::travel_log::ev::CUT != 0 || t.modes & nd_sim::travel_log::MODE_LIFT != 0 {
                    continue;
                }
                if t.modes & nd_sim::travel_log::mode_bit(TripMode::Car) != 0 {
                    mins.push(t.minutes as f32);
                } else if t.modes & bike != 0 && t.modes & !(bike | walk) == 0 {
                    bikes.push(t.minutes as f32);
                }
            }
        }
    };
    while w.clock.tick < end {
        let t = Instant::now();
        w.tick(&mut minds);
        tick_ms.push(t.elapsed().as_secs_f32() * 1000.0);
        w.drain_events();
        let now = w.vehicles.stats.trips_today;
        for i in 0..now.len().min(16) {
            total[i] += if now[i] >= last[i] { now[i] - last[i] } else { now[i] };
        }
        last = now;
        let cr = w.driving.crashes_today;
        crashes += if cr >= last_crash { cr - last_crash } else { cr };
        last_crash = cr;
        for r in &w.driving.recent {
            if seen_crash.insert(r.id) {
                *crash_causes.entry(format!("{}{}", r.cause.label(), if r.drunk { " (drunk)" } else { "" })).or_default() += 1;
                // [final pass] Where the rear-ends happen: the car run into,
                // on a lane up to a light (its stop line moved back for a
                // bike box or not; the light's green stretched for riders
                // now or not), in a junction, or elsewhere.
                if r.cause.label() == "rear-end" {
                    *rear_where.entry(rear_end_place(&w, r.pos)).or_default() += 1;
                }
            }
        }
        let tick = w.clock.tick;
        walker_wait_min += w.peds.waiting_now as u64;
        rider_wait_min += w.peds.riders_waiting_now as u64;
        for (id, c) in w.citizens.iter() {
            let Activity::Traveling { path, .. } = &c.activity else { continue };
            match c.mode {
                TravelMode::Walk => {
                    if path.len() >= 2 {
                        let first = path[0];
                        let key = (id, path.len(), first.x.to_bits() ^ first.y.to_bits().rotate_left(7));
                        if seen_walks.insert(key) {
                            let straight = first.distance(*path.last().unwrap());
                            if straight > 50.0 {
                                let len: f32 = path.windows(2).map(|p| p[0].distance(p[1])).sum();
                                detours.push(len / straight);
                            }
                        }
                    }
                    if let Some(wk) = w.peds.walkers.get(&id) {
                        if let Some((cr, _, _)) = wk.waiting.filter(|(_, _, since)| tick.saturating_sub(*since) == 15) {
                            stands15 += 1;
                            let x = &w.walk.crossings[cr as usize];
                            let lit = w.peds.crossings.get(cr as usize).is_some_and(|i| i.signal.is_some());
                            let lanes = w.roads.try_segment(x.segment).map_or(0, |s| s.lanes_fwd + s.lanes_bwd);
                            let what = if x.kind == nd_sim::walk::CrossingKind::Jay {
                                "jaywalk"
                            } else if lit {
                                "walk light"
                            } else if x.button {
                                "button"
                            } else if x.marked() {
                                "zebra"
                            } else {
                                "unmarked"
                            };
                            let shown = match w.peds.crossings.get(cr as usize).and_then(|i| i.signal) {
                                Some((k, ap)) if w.traffic.peds.walk_shown(k as usize, ap as usize) => " (walk on now)",
                                Some(_) => " (walk off now)",
                                None => "",
                            };
                            *stands_by.entry(format!("{what}, {lanes} lanes{shown}")).or_default() += 1;
                        }
                    }
                }
                TravelMode::Bike => {
                    // [r29-cycling] What the riders standing at a stop wait at.
                    if c.pos.distance(c.prev_pos) < 0.05 {
                        if let Some(r) = w.peds.riders.get(&id) {
                            if let Some((k, _)) = r.waiting {
                                let room = if r.box_wait.is_some() { ", for room" } else { "" };
                                let what = if k & nd_sim::pedestrians::RIDER_CORE_STOP != 0 {
                                    // [third fix pass] By node too.
                                    let e = core_edge_by.entry(k & !nd_sim::pedestrians::RIDER_CORE_STOP).or_default();
                                    e.0 += 1;
                                    e.1 += r.box_wait.is_some() as u64;
                                    format!("a junction's core edge (no crosswalk){room}")
                                } else {
                                    let x = &w.walk.crossings[k as usize];
                                    let lit = w.peds.crossings.get(k as usize).is_some_and(|i| i.signal.is_some());
                                    format!("{:?}{}{room}", x.kind, if lit { " lit" } else { "" })
                                };
                                *wait_at.entry(what).or_default() += 1;
                            }
                        }
                    }
                    if let Some(n) = in_box(c.pos).filter(|_| c.pos.distance(c.prev_pos) < 0.05) {
                        riders_in_box += 1;
                        // [r29-cycling] Where in the core: past the
                        // junction's crosswalks, short of them (at a stop
                        // line or in its queue, inside the widest street's
                        // half width), or at a junction with no open
                        // junction crosswalk (a roundabout, unmarked).
                        let ring = w.roads.node(nd_sim::roads::NodeId(n)).segments.iter().any(|&s| w.roads.try_segment(s).is_some_and(|sg| sg.ring));
                        let what = if !inner.contains_key(&n) {
                            if ring { "roundabout (no junction crosswalk)" } else { "no open junction crosswalk" }
                        } else if in_inner(c.pos).is_some() {
                            "past the crosswalks"
                        } else {
                            "short of the crosswalks (stop line, queue)"
                        };
                        *core_where.entry(what).or_default() += 1;
                        {
                            let r = w.peds.riders.get(&id);
                            let why = match r.and_then(|r| r.waiting) {
                                Some((cr, _)) if cr & nd_sim::pedestrians::RIDER_CORE_STOP != 0 => format!("waiting at {} junction's core edge", if cr & !nd_sim::pedestrians::RIDER_CORE_STOP == n { "this" } else { "another" }),
                                Some((cr, _)) => {
                                    let x = &w.walk.crossings[cr as usize];
                                    let lit = w.peds.crossings.get(cr as usize).is_some_and(|i| i.signal.is_some());
                                    let whose = if x.node.is_some_and(|m| m.0 == n) { "this junction's" } else if x.node.is_some() { "another junction's" } else { "a mid-block" };
                                    format!("waiting at {whose} {:?}{}{}", x.kind, if lit { " lit" } else { "" }, if r.is_some_and(|r| r.box_wait.is_some()) { ", for room" } else { "" })
                                }
                                None if r.is_some_and(|r| r.queue > 0) => format!("queued ({})", head_of(&w, id, n)),
                                None if r.is_some_and(|r| r.held > 0) => "held behind a rider".to_string(),
                                None => "other".to_string(),
                            };
                            // [r29-cycling] Why, in every part of the core.
                            let turn_box = why.starts_with("waiting at this junction's Junction lit") && r.and_then(|r| r.waiting).is_some_and(|(cr, _)| cr & nd_sim::pedestrians::RIDER_CORE_STOP == 0 && (w.walk.crossings[cr as usize].mid - c.pos).dot(glam::Vec2::from_angle(c.heading)) < 0.0);
                            *core_why.entry((what, if turn_box { "in a two-stage turn box".to_string() } else { why.clone() })).or_default() += 1;
                            if what == "no open junction crosswalk" {
                                let e = unmarked_by_node.entry(n).or_default();
                                e.0 += 1;
                                *e.1.entry(why).or_default() += 1;
                            }
                        }
                    }
                    if let Some(node) = in_inner(c.pos).filter(|_| c.pos.distance(c.prev_pos) < 0.05) {
                        let r = w.peds.riders.get(&id);
                        let why = match r.and_then(|r| r.waiting) {
                            Some((cr, _)) if cr & nd_sim::pedestrians::RIDER_CORE_STOP != 0 => format!("waiting at {} junction's core edge", if cr & !nd_sim::pedestrians::RIDER_CORE_STOP == node { "this" } else { "another" }),
                            Some((cr, _)) => {
                                let x = &w.walk.crossings[cr as usize];
                                let lit = w.peds.crossings.get(cr as usize).is_some_and(|i| i.signal.is_some());
                                // A crosswalk of this junction behind the
                                // rider, its light: a two-stage left turn's
                                // turn box (branch only).
                                let behind = (x.mid - c.pos).dot(glam::Vec2::from_angle(c.heading)) < 0.0;
                                if lit && behind && x.node.is_some_and(|n| n.0 == node) {
                                    "in a two-stage turn box".to_string()
                                } else {
                                    // [r29-cycling] Whose crossing, and why.
                                    let whose = if x.node.is_some_and(|n| n.0 == node) { "this junction's" } else { "another junction's" };
                                    let why = if r.is_some_and(|r| r.box_wait.is_some()) { ", for room past it" } else { "" };
                                    format!("waiting at {whose} {:?} crossing{}{why}", x.kind, if lit { " with lights" } else { "" })
                                }
                            }
                            None if r.is_some_and(|r| r.queue > 0) => format!("queued behind a waiting rider ({})", head_of(&w, id, node)),
                            None if r.is_some_and(|r| r.held > 0) => "held behind a rider".to_string(),
                            None => "other".to_string(),
                        };
                        let e = inner_by_node.entry(node).or_default();
                        e.0 += 1;
                        *e.1.entry(why.clone()).or_default() += 1;
                        *inner_why.entry(why).or_default() += 1;
                    }
                }
            }
        }
        for r in &w.peds.recent {
            if !seen_inc.insert((r.tick, r.citizen, r.hurt)) {
                continue;
            }
            let near = w.walk.crossings.iter().enumerate().map(|(i, x)| (i, nd_sim::geom::project_on_segment(r.pos, w.walk.nodes[x.a as usize].pos, w.walk.nodes[x.b as usize].pos).1.distance(r.pos))).min_by(|a, b| a.1.total_cmp(&b.1));
            let cause = match near {
                _ if r.jaywalking => "jaywalking".to_string(),
                Some((i, d)) if d < 6.0 => {
                    let x = &w.walk.crossings[i];
                    let lit = w.peds.crossings.get(i).is_some_and(|c| c.signal.is_some());
                    let lanes = w.roads.try_segment(x.segment).map_or(0, |s| s.lanes_fwd + s.lanes_bwd);
                    let what = if x.kind == nd_sim::walk::CrossingKind::Jay {
                        "jaywalking"
                    } else if lit {
                        "crosswalk (walk light)"
                    } else if x.button {
                        "crosswalk (button)"
                    } else if x.marked() {
                        "crosswalk (zebra)"
                    } else if x.ring {
                        "unmarked (roundabout)"
                    } else {
                        "unmarked"
                    };
                    format!("{what}, {lanes} lanes")
                }
                _ => "no crossing near".to_string(),
            };
            by_cause.entry(cause).or_default()[r.hurt as usize] += 1;
        }
        {
            let mut walkers_on: HashMap<(i32, i32), Vec<glam::Vec2>> = HashMap::new();
            for &(_, pid) in &w.peds.occupants {
                if let Some(p) = w.citizens.get(pid).filter(|p| p.mode == TravelMode::Walk) {
                    walkers_on.entry(((p.pos.x / 8.0).floor() as i32, (p.pos.y / 8.0).floor() as i32)).or_default().push(p.pos);
                }
            }
            if !walkers_on.is_empty() {
                for (cid, c) in w.citizens.iter() {
                    if c.mode != TravelMode::Bike || !c.activity.is_traveling() || c.pos.distance(c.prev_pos) < 4.0 {
                        continue;
                    }
                    let (cx, cy) = ((c.pos.x / 8.0).floor() as i32, (c.pos.y / 8.0).floor() as i32);
                    let hit = (-1..=1).any(|dx| (-1..=1).any(|dy| walkers_on.get(&(cx + dx, cy + dy)).is_some_and(|v| v.iter().any(|&p| nd_sim::geom::project_on_segment(p, c.prev_pos, c.pos).1.distance(p) < 0.9))));
                    bike_walker += hit as u64;
                    // [r29-cycling] On a move at a red (the light it went on
                    // at, `Rider::ran`, is at a junction within 30 m).
                    if hit {
                        let ran_at = w.peds.riders.get(&cid).and_then(|r| r.ran).and_then(|k| {
                            if k & nd_sim::pedestrians::RIDER_CORE_STOP != 0 {
                                w.roads.nodes.get((k & !nd_sim::pedestrians::RIDER_CORE_STOP) as usize).map(|n| n.pos)
                            } else {
                                w.walk.crossings.get(k as usize).map(|x| x.mid)
                            }
                        });
                        bike_walker_red += ran_at.is_some_and(|p| p.distance(c.pos) < 30.0) as u64;
                    }
                }
            }
        }
        // [r29-cycling] Right hooks: a car moving on a right-turn connector
        // with a moving rider within 2.5 m of its body heading the way the
        // car came in (straight on beside it), once per car and rider.
        {
            let mut riders_at: HashMap<(i32, i32), Vec<(CitizenId, glam::Vec2, glam::Vec2)>> = HashMap::new();
            for (id, c) in w.citizens.iter() {
                if c.mode == TravelMode::Bike && c.activity.is_traveling() && c.pos.distance(c.prev_pos) > 1.0 {
                    riders_at.entry(((c.pos.x / 8.0).floor() as i32, (c.pos.y / 8.0).floor() as i32)).or_default().push((id, c.pos, (c.pos - c.prev_pos).normalize_or_zero()));
                }
            }
            for lane in w.traffic.net.lanes.iter().filter(|l| l.is_connector() && l.turn > 0 && !l.cars.is_empty()) {
                let came = lane.point_at(0.0).1;
                for &cid in &lane.cars {
                    let Some(car) = w.traffic.cars.get(cid).filter(|c| c.v >= 1.0) else { continue };
                    let tail = car.pos - glam::Vec2::from_angle(car.heading) * car.length();
                    let (cx, cy) = ((car.pos.x / 8.0).floor() as i32, (car.pos.y / 8.0).floor() as i32);
                    for dx in -1..=1 {
                        for dy in -1..=1 {
                            for &(rid, p, d) in riders_at.get(&(cx + dx, cy + dy)).into_iter().flatten() {
                                if d.dot(came) > 0.85 && nd_sim::geom::project_on_segment(p, tail, car.pos).1.distance(p) < 2.5 && right_hooks.insert((cid, rid)) {
                                    right_hook_n += 1;
                                }
                            }
                        }
                    }
                }
            }
            if right_hooks.len() > 200_000 {
                right_hooks.clear();
            }
        }
        let tr = &w.traffic;
        for &(cr, pid) in &w.peds.occupants {
            let (Some(info), Some(person)) = (w.peds.crossings.get(cr as usize), w.citizens.get(pid)) else { continue };
            for &(l, _) in &info.lanes {
                let Some(lane) = tr.net.lanes.get(l as usize) else { continue };
                for &cid in &lane.cars {
                    let Some(car) = tr.cars.get(cid) else { continue };
                    if car.v < 3.0 {
                        continue;
                    }
                    let fwd = glam::Vec2::from_angle(car.heading);
                    let tail = car.pos - fwd * car.length();
                    let d = nd_sim::geom::project_on_segment(person.pos, tail, car.pos).1.distance(person.pos);
                    if d < 1.2 + 0.9 {
                        close_passes += 1;
                    }
                }
            }
        }
        for (id, c) in tr.cars.iter() {
            if c.entering || c.in_stunt() {
                continue;
            }
            if c.owned.is_some() {
                speed_sum += c.v as f64;
                speed_n += 1;
            }
            if c.v >= 1.0 {
                continue;
            }
            if c.wait == Wait::Signal {
                red_s += TICK_S;
            }
            if c.wait != Wait::Yield {
                continue;
            }
            yield_s += TICK_S;
            let reason = tr.stop_reason(id);
            let crossing = match reason {
                StopReason::Pedestrians { crossing } | StopReason::Jaywalker { crossing } => crossing,
                _ => continue,
            };
            // How far the nearest person on that crossing is from where
            // this car's lane crosses it.
            let mut base = -c.s;
            let mut d = f32::INFINITY;
            'lanes: for k in c.idx..(c.idx + 16).min(c.route.len()) {
                let l = c.route[k];
                for m in [&tr.peds.holds, &tr.peds.watch] {
                    if let Some(h) = m.get(&l).and_then(|hs| hs.iter().find(|h| Some(h.crossing) == crossing || crossing.is_none())) {
                        let (p, _) = tr.net.lanes[l as usize].point_at(h.s + h.depth * 0.5);
                        d = w.peds.occupants.iter().filter(|o| o.0 == h.crossing).filter_map(|o| w.citizens.get(o.1)).map(|cz| cz.pos.distance(p)).fold(f32::INFINITY, f32::min);
                        break 'lanes;
                    }
                }
                base += tr.net.lanes[l as usize].length;
                if base > 60.0 {
                    break;
                }
            }
            let band = if d < 3.5 {
                "in its lane"
            } else if d < 7.0 {
                "next lane"
            } else if d.is_finite() {
                "7 m or more away"
            } else {
                "nobody on it"
            };
            let kind = if matches!(reason, StopReason::Jaywalker { .. }) { "unmarked" } else { "crossing" };
            *yield_people.entry(if kind == "unmarked" { "unmarked" } else { "crossing" }).or_default() += TICK_S;
            *yield_people.entry(band).or_default() += TICK_S;
        }
        if let Some(at) = spot_at {
            let m = w.clock.minute_of_day();
            // [third fix pass] From `ND_SPOT_HOUR` (default 17) for 3 hours.
            let h0: u32 = std::env::var("ND_SPOT_HOUR").ok().and_then(|s| s.parse().ok()).unwrap_or(17);
            let m = (m as u32 + 24 * 60 - (h0 - 17) * 60) % (24 * 60);
            if (17 * 60..=20 * 60).contains(&m) && m % 20 == 0 {
                spot(&w, at);
            }
            // [third fix pass] Each tick from 18:40 to 19:00: the riders
            // that rode into the junction's core (from outside it) by the way
            // they came, the lights, and those standing within 30 m.
            if (18 * 60 + 40..19 * 60).contains(&m) {
                if let Some(n) = (0..w.roads.nodes.len()).map(|i| nd_sim::roads::NodeId(i as u32)).filter(|&n| w.roads.street_degree(n) >= 3).min_by(|a, b| w.roads.node(*a).pos.distance(at).total_cmp(&w.roads.node(*b).pos.distance(at))) {
                    let c0 = w.roads.node(n).pos;
                    let r0 = w.roads.streets_at(n).map(|s| w.roads.segment(s).half_width()).fold(0.0f32, f32::max);
                    let mut by: std::collections::BTreeMap<i32, u32> = Default::default();
                    let mut standing = 0;
                    for (_, c) in w.citizens.iter() {
                        if c.mode != TravelMode::Bike || !c.activity.is_traveling() || c.pos.distance(c0) > 30.0 {
                            continue;
                        }
                        if c.pos.distance(c.prev_pos) < 0.05 {
                            standing += 1;
                        }
                        if c.prev_pos.distance(c0) >= r0 && nd_sim::geom::project_on_segment(c0, c.prev_pos, c.pos).1.distance(c0) < r0 {
                            let from = c.prev_pos - c0;
                            *by.entry((from.y.atan2(from.x) * 10.0).round() as i32).or_default() += 1;
                        }
                    }
                    let lights = w.traffic.net.node_intersection.get(n.0 as usize).and_then(|&k| w.traffic.net.intersections.get(k)).map(|inter| (0..inter.arms.len()).map(|ap| if inter.connectors.iter().any(|&(l, a)| a == ap && w.traffic.net.lanes[l as usize].turn >= 0 && w.traffic.net.lanes[l as usize].green) { 'G' } else { 'r' }).collect::<String>());
                    println!("    tick {m}: lights {lights:?} standing {standing} in from (bearing x10: riders) {by:?}");
                }
            }
        }
        if (tick - start) % 360 == 0 {
            collect(&w, &mut seen_trips, &mut car_trip_min, &mut bike_trip_min);
        }
        if (tick - start) % 360 == 0 {
            // [r29-cycling] Riders standing now, and how long the waits for
            // room past a junction and at a stop have run; riders who have
            // stood (or inched up a queue) 60+ minutes, which must stay flat.
            let (mut standing, mut box_waits, mut box_long, mut stop_long, mut longest, mut stood60) = (0u32, 0u32, 0u32, 0u32, 0u64, 0u32);
            for (id, c) in w.citizens.iter() {
                if c.mode != TravelMode::Bike || !c.activity.is_traveling() {
                    continue;
                }
                stood60 += w.peds.riders.get(&id).is_some_and(|r| r.stood_since > 0 && tick.saturating_sub(r.stood_since) >= 60) as u32;
                if c.pos.distance(c.prev_pos) > 0.05 {
                    continue;
                }
                standing += 1;
                if let Some(r) = w.peds.riders.get(&id) {
                    let waited = r.waiting.map_or(0, |(_, since)| tick.saturating_sub(since));
                    longest = longest.max(waited);
                    if waited >= 60 && longest == waited {
                        if let Some((cr, _)) = r.waiting.filter(|w| w.0 & nd_sim::pedestrians::RIDER_CORE_STOP != 0) {
                            let n = nd_sim::roads::NodeId(cr & !nd_sim::pedestrians::RIDER_CORE_STOP);
                            println!("    long wait {waited} min: rider at ({:.1},{:.1}) heading {:.2} at the core edge of node {} ({:?}) box_wait {:?} held {} queue {}", c.pos.x, c.pos.y, c.heading, n.0, w.roads.node(n).pos, r.box_wait, r.held, r.queue);
                        } else if let Some((cr, _)) = r.waiting {
                            let x = &w.walk.crossings[cr as usize];
                            let sig = w.peds.crossings.get(cr as usize).and_then(|i| i.signal);
                            let green = sig.map(|(k, _)| w.traffic.net.intersections.get(k as usize).map(|i| (i.phase, i.timer, i.phases.clone())));
                            println!("    long wait {waited} min: rider at ({:.1},{:.1}) heading {:.2} cr {cr} {:?} closed {} mid ({:.1},{:.1}) node {:?} sig {:?} {:?} box_wait {:?} held {} queue {}", c.pos.x, c.pos.y, c.heading, x.kind, x.closed, x.mid.x, x.mid.y, x.node.map(|n| w.roads.node(n).pos), sig, green, r.box_wait, r.held, r.queue);
                        }
                    }
                    if r.box_wait.is_some() {
                        box_waits += 1;
                        box_long += (waited >= 30) as u32;
                    } else {
                        stop_long += (waited >= 30) as u32;
                    }
                }
            }
            let hungry = w.citizens.values().filter(|c| c.satiety < 0.3).count();
            println!("  d{} {:02}h: riders standing {standing}, waiting for room {box_waits} (30+ min {box_long}), other waits 30+ min {stop_long}, standing 60+ min {stood60}, longest wait {longest} min; hungry {hungry} of {}", w.clock.day(), w.clock.hour(), w.citizens.len());
            println!("  d{} {:02}h: give-way s {:.0} (people {:.0}), red lights run {}, jaywalks {}", w.clock.day(), w.clock.hour(), yield_s, yield_people.get("crossing").unwrap_or(&0.0) + yield_people.get("unmarked").unwrap_or(&0.0), w.peds.red_lights_run_total - p0.0, w.peds.jaywalks_total - p0.1);
        }
    }
    collect(&w, &mut seen_trips, &mut car_trip_min, &mut bike_trip_min);
    let p = &w.peds;
    println!("=== over {hours} h ===");
    println!("cyclist red lights run {}", p.red_lights_run_total - p0.0);
    println!("cyclist lawful turns on red (right, or straight at the top of a T, giving way) {}", p.bike_red_give_ways_total - give_ways0);
    println!("jaywalks {}", p.jaywalks_total - p0.1);
    println!("near misses {} people hit {}; close passes (positions) {close_passes}", p.near_misses_total - p0.2, p.collisions_total - p0.3);
    for (cause, [near, hit]) in &by_cause {
        println!("  by cause: {cause}: near misses {near} hit {hit}");
    }
    println!("bike-walker conflicts (a moving rider through a walker on a crossing) {bike_walker}, of which near a light the rider went on at (a turn on red, a red run) {bike_walker_red}");
    println!("don't-block-the-box safety nets: ring breaker {} last resort {}", p.box_ring_total - nets0.0, p.box_starve_total - nets0.1);
    {
        let mut v: Vec<(u32, (u32, u32))> = w.peds.box_nets_by_node.iter().map(|(n, x)| {
            let b = nets_by0.get(n).copied().unwrap_or((0, 0));
            (*n, (x.0 - b.0, x.1 - b.1))
        }).filter(|x| x.1 .0 + x.1 .1 > 0).collect();
        v.sort_by(|a, b| (b.1 .0 + b.1 .1).cmp(&(a.1 .0 + a.1 .1)).then(a.0.cmp(&b.0)));
        let s: Vec<String> = v.iter().take(10).map(|(n, (ring, last))| {
            let p = w.roads.nodes.get(*n as usize).map_or(glam::Vec2::ZERO, |x| x.pos);
            format!("({:.0},{:.0}) {ring}/{last}", p.x, p.y)
        }).collect();
        println!("  safety nets by junction (ring breaker/last resort), {} junctions: {}", v.len(), s.join(", "));
        let why: Vec<String> = nd_sim::pedestrians::RIDER_WAIT_WHY.iter().enumerate().map(|(i, l)| format!("{l} {}", w.peds.rider_wait_why[i] - why0[i])).collect();
        println!("rider-minutes waiting by why: {}", why.join(", "));
        let room = w.peds.dismounts_room_total - dis0.1;
        println!("riders who got off and walked across a junction they were held at two cycles: {} (at its red {}, for room past it {room})", w.peds.dismounts_total - dis0.0, w.peds.dismounts_total - dis0.0 - room);
    }
    println!("right hooks (a car turning right past a rider going straight on beside it, within 2.5 m) {right_hook_n}");
    println!("stuck walkers: stands of 15+ min {stands15}, stuck steps {} stuck replans {}", p.stuck_steps_total - p0.4, p.stuck_replans_total - p0.5);
    println!("  stands of 15+ min by crossing: {stands_by:?}");
    println!("rider-minutes standing inside a junction (past its crosswalks) {}: {:?}", inner_why.values().sum::<u64>(), inner_why);
    let mut worst: Vec<_> = inner_by_node.iter().collect();
    worst.sort_by(|a, b| b.1 .0.cmp(&a.1 .0).then(a.0.cmp(b.0)));
    for (n, (total, why)) in worst.iter().take(8) {
        let p = w.roads.node(nd_sim::roads::NodeId(**n)).pos;
        let mut v: Vec<_> = why.iter().collect();
        v.sort_by(|a, b| b.1.cmp(a.1));
        println!("  worst junction ({:.0},{:.0}) r {:.1}: {total}: {:?}", p.x, p.y, inner.get(n).map_or(0.0, |x| x.1), &v[..v.len().min(4)]);
    }
    println!("  of which outside two-stage turn boxes {}", inner_why.iter().filter(|(k, _)| !k.contains("turn box")).map(|(_, v)| v).sum::<u64>());
    println!("walker-minutes waiting at kerbs {walker_wait_min}, rider-minutes waiting {rider_wait_min}, rider-minutes standing inside a junction box {riders_in_box}");
    println!("  junction box minutes by where: {core_where:?}");
    {
        // [third fix pass] Where the stands at core edges are, and what the
        // riders' route choice now counts each such junction (its smoothed
        // wait, ticks).
        let mut v: Vec<(u32, (u64, u64))> = core_edge_by.iter().map(|(k, x)| (*k, *x)).collect();
        v.sort_by(|a, b| b.1 .0.cmp(&a.1 .0).then(a.0.cmp(&b.0)));
        for (n, (all, room)) in v.iter().take(8) {
            let id = nd_sim::roads::NodeId(*n);
            let sig = w.traffic.net.node_intersection.get(*n as usize).and_then(|&k| w.traffic.net.intersections.get(k)).is_some_and(|i| i.signalized);
            let p = w.roads.nodes.get(*n as usize).map_or(glam::Vec2::ZERO, |x| x.pos);
            println!("    core edge stands at node {n} ({:.0},{:.0}){}: {all} (for room {room}); smoothed wait now {:?}", p.x, p.y, if sig { " signalled" } else { "" }, w.peds.junction_wait.get(&id.0).map(|x| x.0.round()));
        }
        let mut jw: Vec<(u32, f32)> = w.peds.junction_wait.iter().map(|(k, x)| (*k, x.0)).collect();
        jw.sort_by(|a, b| b.1.total_cmp(&a.1).then(a.0.cmp(&b.0)));
        println!("  junctions with a smoothed rider wait over 10 ticks at the end: {} of {}; top {:?}", jw.iter().filter(|x| x.1 > 10.0).count(), jw.len(), jw.iter().take(6).map(|(n, x)| (*n, x.round())).collect::<Vec<_>>());
    }
    println!("  rider-minutes standing at a stop, by stop: {wait_at:?}; signalled junctions with no crosswalk {}", w.peds.cores.iter().filter(|c| c.3 && w.traffic.net.node_intersection.get(c.0 .0 as usize).and_then(|&k| w.traffic.net.intersections.get(k)).is_some_and(|i| i.signalized)).count());
    for (what, _) in core_where.iter() {
        let mut v: Vec<(&String, &u64)> = core_why.iter().filter(|((w2, _), _)| w2 == what).map(|((_, k), n)| (k, n)).collect();
        v.sort_by(|a, b| b.1.cmp(a.1));
        println!("    {what}: {:?}", &v[..v.len().min(6)]);
    }
    let mut worst: Vec<_> = unmarked_by_node.iter().collect();
    worst.sort_by(|a, b| b.1 .0.cmp(&a.1 .0).then(a.0.cmp(b.0)));
    for (n, (total, why)) in worst.iter().take(6) {
        let p = w.roads.node(nd_sim::roads::NodeId(**n)).pos;
        let lit = w.traffic.net.node_intersection.get(**n as usize).and_then(|&k| w.traffic.net.intersections.get(k)).is_some_and(|i| i.signalized);
        let mut v: Vec<_> = why.iter().collect();
        v.sort_by(|a, b| b.1.cmp(a.1));
        println!("    no-crosswalk junction ({:.0},{:.0}){}: {total}: {:?}", p.x, p.y, if lit { " signalled" } else { "" }, &v[..v.len().min(4)]);
    }
    let people = yield_people.get("crossing").unwrap_or(&0.0) + yield_people.get("unmarked").unwrap_or(&0.0);
    println!(
        "car give-way {:.0} vehicle-s; for people {:.0} s ({:.0}%: crossing {:.0}, unmarked {:.0}); person in its lane {:.0}, next lane {:.0}, 7 m+ {:.0}, nobody {:.0}; red light {:.0} s",
        yield_s,
        people,
        people * 100.0 / yield_s.max(1.0),
        yield_people.get("crossing").unwrap_or(&0.0),
        yield_people.get("unmarked").unwrap_or(&0.0),
        yield_people.get("in its lane").unwrap_or(&0.0),
        yield_people.get("next lane").unwrap_or(&0.0),
        yield_people.get("7 m or more away").unwrap_or(&0.0),
        yield_people.get("nobody on it").unwrap_or(&0.0),
        red_s
    );
    println!("private cars on the road: mean speed {:.2} m/s", speed_sum / speed_n.max(1) as f64);
    let n = car_trip_min.len();
    println!("car trips finished {n}: clock min mean {:.0} p50 {:.0} p90 {:.0}", car_trip_min.iter().sum::<f32>() / n.max(1) as f32, q(&mut car_trip_min, 0.5), q(&mut car_trip_min, 0.9));
    let nb = bike_trip_min.len();
    println!("bike trips finished {nb}: clock min mean {:.1} p50 {:.0} p90 {:.0}", bike_trip_min.iter().sum::<f32>() / nb.max(1) as f32, q(&mut bike_trip_min, 0.5), q(&mut bike_trip_min, 0.9));
    let tot: u32 = total.iter().sum();
    println!("trips begun {tot}: car {:.1}% bike {:.1}% walk {:.1}%", total[TripMode::Car.index()] as f64 * 100.0 / tot.max(1) as f64, total[TripMode::Bike.index()] as f64 * 100.0 / tot.max(1) as f64, total[TripMode::Walk.index()] as f64 * 100.0 / tot.max(1) as f64);
    let nd = detours.len();
    println!("walk detours (route / straight, walks over 50 m) n {nd}: mean {:.3} p50 {:.3} p90 {:.3}", detours.iter().sum::<f32>() / nd.max(1) as f32, q(&mut detours, 0.5), q(&mut detours, 0.9));
    println!("crashes {crashes}: by cause {crash_causes:?}");
    println!("  rear-ends by where the car run into stood: {rear_where:?}");
    let mean = tick_ms.iter().sum::<f32>() / tick_ms.len().max(1) as f32;
    println!("tick ms mean {mean:.1} p50 {:.1} p95 {:.1}", q(&mut tick_ms, 0.5), q(&mut tick_ms, 0.95));
    println!("end: day {} people {} (was {pop0}) treasury {:.0} (was {cash0:.0})", w.clock.day(), w.citizens.len(), w.economy.treasury);
    println!("DONE");
}
