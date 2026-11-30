//! [r23-roads] Which roads traffic uses and how long car trips take, over a
//! run of a save: vehicle-km by road class (highway and slip roads,
//! avenues, streets, junction boxes), private car trips (door to door and
//! the time at the wheel), standing and stuck cars, why cars wait, route
//! searches that hit the expansion cap, population and treasury. Not part
//! of the game.
//!
//! cargo run --profile fast -p nd_sim --example r23_roads_probe -- <save.ron> [ticks]
use nd_minds::RuleBasedMind;
use nd_sim::citizens::{Activity, TripMode};
use nd_sim::traffic::{route_search_stats, LaneKind, Wait};
use nd_sim::{CitizenId, World};
use std::collections::{BTreeMap, HashMap};

/// The class of the road a lane belongs to.
fn class(w: &World, lane: u32) -> &'static str {
    let Some(l) = w.traffic.net.lanes.get(lane as usize) else { return "other" };
    match l.kind {
        LaneKind::Connector { .. } => "junction",
        LaneKind::Road { segment, .. } => {
            let s = w.roads.segment(segment);
            if s.is_highway() || s.ramp {
                "highway"
            } else if s.lanes() >= 4 || (s.lanes() >= 2 && (s.lanes_fwd == 0 || s.lanes_bwd == 0)) {
                "avenue"
            } else {
                "street"
            }
        }
    }
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let ticks: u64 = args.get(2).and_then(|s| s.parse().ok()).unwrap_or(1440);
    let t0 = std::time::Instant::now();
    let mut w = World::read_save(&args[1]).expect("load");
    eprintln!("loaded in {:.1}s", t0.elapsed().as_secs_f32());
    // ND_LIST_SIGNS=1: the junctions without signals that have a give way or
    // stop approach (where the signs stand), for screenshots; then stop.
    if std::env::var_os("ND_LIST_SIGNS").is_some() {
        let net = &w.traffic.net;
        for inter in net.intersections.iter().filter(|i| !i.signalized && i.approaches >= 3) {
            let ctl: Vec<String> = net.approaches.iter().filter(|a| a.node == inter.node).map(|a| format!("{:?}", a.control)).collect();
            if ctl.iter().any(|c| c == "GiveWay" || c == "Stop") {
                let p = w.roads.node(inter.node).pos;
                println!("junction ({:.0},{:.0}) {}", p.x, p.y, ctl.join(" "));
            }
        }
        return;
    }
    let pop0 = w.citizens.len();
    let treas0 = w.economy.treasury;
    println!("start day {} {:02}h pop {} treasury {:.0} vehicles {}", w.clock.day(), w.clock.hour(), pop0, treas0, w.traffic.cars.len());
    let s0 = route_search_stats();
    let mut minds = RuleBasedMind::default();
    let mut km: BTreeMap<&'static str, (f64, f64)> = BTreeMap::new();
    // Per citizen on a car trip: (started, ticks at the wheel).
    let mut live: HashMap<CitizenId, (u64, u32)> = HashMap::new();
    let (mut trips, mut door_min, mut wheel_min) = (0u64, 0f64, 0f64);
    let mut trip_mins: Vec<f32> = Vec::new();
    let (mut samples, mut on_road, mut standing, mut stuck) = (0u64, 0u64, 0u64, 0u64);
    let mut waits: BTreeMap<String, u64> = BTreeMap::new();
    // Cars stuck > 5 min: why they wait, and the control of their lane's approach.
    let mut stuck_why: BTreeMap<String, u64> = BTreeMap::new();
    // The head of each stuck car's queue (following `blocked_by`): where it
    // stands (20 m cells), why it waits and its lane's control.
    let mut heads: BTreeMap<(i32, i32), (u64, BTreeMap<String, u64>)> = BTreeMap::new();
    let started = std::time::Instant::now();
    let t_start = w.clock.tick;
    for k in 0..ticks {
        w.tick(&mut minds);
        let tick = w.clock.tick;
        for c in w.traffic.cars.values() {
            let d = c.pos.distance(c.prev_pos) as f64;
            if d > 400.0 {
                continue;
            }
            let Some(&lane) = c.route.get(c.idx) else { continue };
            let e = km.entry(class(&w, lane)).or_default();
            e.0 += d / 1000.0;
            if c.owned.is_some() && c.bus.is_none() {
                e.1 += d / 1000.0;
            }
        }
        if k % 5 == 0 {
            samples += 1;
            for (cid, c) in w.traffic.cars.iter() {
                if c.owned.is_none() || c.bus.is_some() {
                    continue;
                }
                on_road += 1;
                if c.v < 0.5 {
                    standing += 1;
                    *waits.entry(format!("{:?}", c.wait)).or_default() += 1;
                }
                if c.stalled > 300.0 {
                    stuck += 1;
                    let ctl = c.route.get(c.idx).and_then(|&l| w.traffic.net.lanes.get(l as usize)).map_or("-".to_string(), |l| format!("{:?}", w.traffic.net.control_of(l))); // BRANCH
                    *stuck_why.entry(format!("{:?}/{ctl}", c.wait)).or_default() += 1;
                    let (mut hid, mut h) = (cid, c);
                    for _ in 0..60 {
                        match h.blocked_by.and_then(|b| w.traffic.cars.get(b).map(|n| (b, n))) {
                            Some((b, n)) if b != cid => (hid, h) = (b, n),
                            _ => break,
                        }
                    }
                    let hl = h.route.get(h.idx).and_then(|&l| w.traffic.net.lanes.get(l as usize));
                    let hctl = hl.map_or("-".to_string(), |l| format!("{:?}{}", w.traffic.net.control_of(l), if l.is_connector() { "/box" } else if l.highway { "/hwy" } else { "" })); // BRANCH
                    let e = heads.entry(((h.pos.x / 20.0).round() as i32 * 20, (h.pos.y / 20.0).round() as i32 * 20)).or_default();
                    e.0 += 1;
                    // A yielding head: at a junction with or without signals,
                    // turning left / straight / right, how long it has stood.
                    let how = if h.wait == Wait::Yield {
                        let next = h.route.get(h.idx + 1).and_then(|&l| w.traffic.net.lanes.get(l as usize));
                        let sig = next.and_then(|n| match n.kind {
                            LaneKind::Connector { node, .. } => w.traffic.net.node_intersection.get(node.0 as usize).and_then(|&i| w.traffic.net.intersections.get(i)).map(|i| if i.signalized { "sig" } else { "unsig" }),
                            _ => None,
                        });
                        let turn = next.map_or("?", |n| if n.turn < 0 { "L" } else if n.turn > 0 { "R" } else { "S" });
                        // Which crossing holds it: lights, push button (red now), zebra.
                        let cr = match w.traffic.stop_reason(hid) {
                            nd_sim::traffic::StopReason::Pedestrians { crossing: Some(x) } | nd_sim::traffic::StopReason::Jaywalker { crossing: Some(x) } => {
                                let k = w.walk.crossings.get(x as usize);
                                let lit = w.peds.crossings.get(x as usize).is_some_and(|i| i.signal.is_some());
                                format!("#{x}{}{}{}", if lit { ":lights" } else { "" }, if k.is_some_and(|k| k.button) { if w.peds.buttons.contains_key(&x) { ":button-on" } else { ":button" } } else { "" }, if k.is_some_and(|k| k.marked()) { "" } else { ":unmarked" })
                            }
                            _ => String::new(),
                        };
                        format!("/{}/{turn}/{}{cr}", sig.unwrap_or("-"), w.traffic.stop_reason(hid).key())
                    } else {
                        String::new()
                    };
                    *e.1.entry(format!("{:?}/{hctl}{how}", h.wait)).or_default() += 1;
                }
            }
        }
        let mut seen = std::collections::HashSet::new();
        for (id, c) in w.citizens.iter() {
            if c.commute.mode != Some(TripMode::Car) {
                continue;
            }
            seen.insert(id);
            let e = live.entry(id).or_insert((c.commute.started, 0));
            if e.0 != c.commute.started {
                if e.0 >= t_start && e.1 > 0 {
                    trips += 1;
                    let m = tick.saturating_sub(e.0) as f32;
                    door_min += m as f64;
                    wheel_min += e.1 as f64;
                    trip_mins.push(m);
                }
                *e = (c.commute.started, 0);
            }
            if matches!(c.activity, Activity::Driving { .. }) {
                e.1 += 1;
            }
        }
        let gone: Vec<CitizenId> = live.keys().filter(|id| !seen.contains(id)).copied().collect();
        for id in gone {
            let (st, wheel) = live.remove(&id).unwrap();
            if st >= t_start && wheel > 0 {
                trips += 1;
                let m = tick.saturating_sub(st) as f32;
                door_min += m as f64;
                wheel_min += wheel as f64;
                trip_mins.push(m);
            }
        }
        if k % 240 == 239 {
            eprintln!("  {} ticks {:.0}s", k + 1, started.elapsed().as_secs_f32());
        }
    }
    let s1 = route_search_stats();
    let tot: (f64, f64) = km.values().fold((0.0, 0.0), |a, b| (a.0 + b.0, a.1 + b.1));
    println!("-- vehicle-km by road class over {ticks} ticks (all vehicles | private cars)");
    for (c, (a, p)) in &km {
        println!("  {c:<9} {a:>9.1} km {:>5.1}%  | {p:>9.1} km {:>5.1}%", a * 100.0 / tot.0.max(1e-9), p * 100.0 / tot.1.max(1e-9));
    }
    let road = |m: &BTreeMap<&str, (f64, f64)>, c: &str| m.get(c).map_or(0.0, |x| x.1);
    let on_roads = road(&km, "highway") + road(&km, "avenue") + road(&km, "street");
    println!("  private car-km on highways+avenues {:.1}% of road km (highway {:.1}%, avenue {:.1}%, street {:.1}%)", (road(&km, "highway") + road(&km, "avenue")) * 100.0 / on_roads.max(1e-9), road(&km, "highway") * 100.0 / on_roads.max(1e-9), road(&km, "avenue") * 100.0 / on_roads.max(1e-9), road(&km, "street") * 100.0 / on_roads.max(1e-9));
    trip_mins.sort_by(|a, b| a.total_cmp(b));
    let med = trip_mins.get(trip_mins.len() / 2).copied().unwrap_or(0.0);
    let p90 = trip_mins.get(trip_mins.len() * 9 / 10).copied().unwrap_or(0.0);
    println!("car trips finished {trips}: door to door mean {:.1} min (med {med:.0}, p90 {p90:.0}), at the wheel mean {:.1} min", door_min / trips.max(1) as f64, wheel_min / trips.max(1) as f64);
    println!("private cars on the road (mean) {:.0}, standing {:.1}%, stuck >5 min (mean) {:.1}", on_road as f64 / samples.max(1) as f64, standing as f64 * 100.0 / on_road.max(1) as f64, stuck as f64 / samples.max(1) as f64);
    let wl: Vec<String> = waits.iter().map(|(k, v)| format!("{k} {:.1}%", *v as f64 * 100.0 / standing.max(1) as f64)).collect();
    println!("  standing because: {}", wl.join(", "));
    let sw: Vec<String> = stuck_why.iter().map(|(k, v)| format!("{k} {:.2}", *v as f64 / samples.max(1) as f64)).collect();
    println!("  stuck >5 min by wait/control (mean count): {}", sw.join(", "));
    let mut hv: Vec<_> = heads.iter().collect();
    hv.sort_by(|a, b| b.1 .0.cmp(&a.1 .0));
    for ((x, y), (n, why)) in hv.into_iter().take(8) {
        let wl: Vec<String> = why.iter().map(|(k, v)| format!("{k} {v}")).collect();
        println!("  stuck queue head at ({x},{y}): {:.2} cars (mean) {}", *n as f64 / samples.max(1) as f64, wl.join(", "));
    }
    let n = s1.0 - s0.0;
    println!("route searches {n}, hit the {} cap {} ({:.2}%), mean lanes expanded {:.0}", nd_sim::traffic::ROUTE_EXPANSION_CAP, s1.1 - s0.1, (s1.1 - s0.1) as f64 * 100.0 / n.max(1) as f64, (s1.2 - s0.2) as f64 / n.max(1) as f64);
    let _ = Wait::Free;
    println!("end day {} pop {} ({:+}) treasury {:.0} ({:+.0})", w.clock.day(), w.citizens.len(), w.citizens.len() as i64 - pop0 as i64, w.economy.treasury, w.economy.treasury - treas0);
    println!("sim wall time {:.0}s (fast profile)", started.elapsed().as_secs_f32());
}
