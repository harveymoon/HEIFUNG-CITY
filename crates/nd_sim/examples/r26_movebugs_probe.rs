//! [r26-movebugs] PT31-22 / PT31-17 / PT31-24: runs a saved city headless
//! and counts walkers and riders off the walk graph or on a closed tunnel's
//! line above ground, long trips by kind, car deliveries finished and
//! circling, and when deliveries reach town.
//!
//! `cargo run --profile fast -p nd_sim --example r26_movebugs_probe -- <save.ron> [days] [--carsonly X,Y] [--tunnels X,Y]`
//!
//! `--tunnels X,Y` lists the tunnel roads within 120 m of the point;
//! `--carsonly X,Y` sets the nearest tunnel road there to Cars only (and
//! implements it) right after loading, as Harvey did on DC2 day 53.

use nd_minds::RuleBasedMind;
use nd_sim::citizens::{Activity, TravelMode};
use glam::Vec2;
use nd_sim::plan::Gesture;
use nd_sim::vehicle::Errand;
use nd_sim::World;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::time::Instant;

fn point(s: &str) -> Vec2 {
    let v: Vec<f32> = s.split(',').map(|x| x.trim().parse().unwrap()).collect();
    Vec2::new(v[0], v[1])
}

fn kind_of(w: &World, c: &nd_sim::traffic::Car) -> String {
    let driverless_owned = !w.citizens.contains_key(c.citizen) && c.owned.and_then(|v| w.vehicles.cars.get(v)).is_some_and(|o| w.citizens.contains_key(o.owner));
    let base = match c.errand {
        Errand::Trip => "trip",
        Errand::Search { .. } => "search",
        Errand::ToLot(_) => "to_lot",
        Errand::ToKerb => "to_kerb",
        Errand::Sale(_) => "sale",
        Errand::Deliver => "deliver",
        Errand::Leave => "leave",
        Errand::Haul { .. } => "haul",
        Errand::Return(_) => "return",
        Errand::Patrol(_) => "patrol",
        Errand::Tow(_) => "tow",
        Errand::Recover(_) => "recover",
        Errand::Taxi(_) => "taxi",
        Errand::Through => "through",
        _ => "other",
    };
    let who = if c.bus.is_some() {
        "bus/"
    } else if c.errand == Errand::Deliver || (driverless_owned && matches!(c.errand, Errand::Search { .. } | Errand::ToKerb | Errand::ToLot(_))) {
        "delivery/"
    } else if w.citizens.contains_key(c.citizen) {
        "private/"
    } else {
        ""
    };
    format!("{who}{base}")
}

/// Tunnel street segments that are not walkable (Cars only), as (a, b, reach).
fn closed_tunnels(w: &World) -> Vec<(Vec2, Vec2, f32)> {
    let at = std::env::args().collect::<Vec<_>>().windows(2).find(|a| a[0] == "--at").map(|a| point(&a[1]));
    w.roads.alive_segments().filter(|(_, s)| s.tunnel && s.is_street() && !s.walkable()).filter(|(sid, _)| at.is_none_or(|p| { let (a, b) = w.roads.segment_points(*sid); nd_sim::geom::project_on_segment(p, a, b).1.distance(p) < 200.0 })).map(|(sid, s)| {
        let (a, b) = w.roads.segment_points(sid);
        (a, b, s.half_width() + 3.0)
    }).collect()
}

thread_local! {
    static SURFACE: std::cell::RefCell<Vec<(Vec2, Vec2, f32)>> = const { std::cell::RefCell::new(Vec::new()) };
}

/// On a closed tunnel's line, going along it, and on no surface street
/// (or path) that runs the same way there.
fn on_line(lines: &[(Vec2, Vec2, f32)], p: Vec2, dir: Option<Vec2>) -> bool {
    let along = |a: Vec2, b: Vec2, r: f32| {
        let (_, q) = nd_sim::geom::project_on_segment(p, a, b);
        q.distance(p) <= r && dir.is_none_or(|d| d.dot((b - a).normalize_or_zero()).abs() > 0.8)
    };
    lines.iter().any(|&(a, b, r)| along(a, b, r)) && SURFACE.with(|s| !s.borrow().iter().any(|&(a, b, r)| along(a, b, r)))
}

fn set_surface(w: &World) {
    let v: Vec<(Vec2, Vec2, f32)> = w.roads.alive_segments().filter(|(_, s)| !s.tunnel && s.walkable()).map(|(sid, s)| {
        let (a, b) = w.roads.segment_points(sid);
        (a, b, s.half_width() + 6.0)
    }).collect();
    SURFACE.with(|s| *s.borrow_mut() = v);
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let days: u64 = args.get(2).and_then(|s| s.parse().ok()).unwrap_or(1);
    let flag = |k: &str| args.iter().position(|a| a == k).and_then(|i| args.get(i + 1)).map(|s| point(s));
    let t0 = Instant::now();
    let mut w = World::from_save_bytes(&std::fs::read(&args[1]).unwrap()).expect("load");
    println!("loaded in {:.1}s: day {} {:02}:{:02}, population {}, treasury {:.0}", t0.elapsed().as_secs_f32(), w.clock.day(), w.clock.hour(), w.clock.minute_of_day() % 60, w.citizens.len(), w.economy.treasury);
    if let Some(p) = flag("--tunnels").or(flag("--carsonly")) {
        for (id, g) in w.master.gestures.iter() {
            let Gesture::Road { points, elevation, car_only, kind, lanes_fwd, lanes_bwd, .. } = g else { continue };
            let near = points.windows(2).any(|s| nd_sim::geom::project_on_segment(p, s[0], s[1]).1.distance(p) < 120.0);
            if near && elevation.iter().any(|l| *l < 0.0) {
                println!("tunnel gesture {} {:?} {}+{} use {:?} car_only {:?} points {:?} levels {:?}", id.0, kind, lanes_fwd, lanes_bwd, nd_sim::roads::RoadUse::of(*kind, *lanes_fwd, *lanes_bwd, *car_only), car_only, points, elevation);
            }
        }
        for (sid, s) in w.roads.alive_segments() {
            let (a, b) = w.roads.segment_points(sid);
            if s.tunnel && nd_sim::geom::project_on_segment(p, a, b).1.distance(p) < 120.0 {
                println!("  tunnel seg {} {:?}->{:?} walkable {} car_only {:?} levels {:.1}/{:.1}", sid.0, a, b, s.walkable(), s.car_only, w.roads.node(s.a).level, w.roads.node(s.b).level);
            }
        }
        let below = w.walk.nodes.iter().filter(|n| n.level < 0.0 && n.pos.distance(p) < 150.0).count();
        println!("  walk nodes below ground within 150 m: {below}");
    }
    let open_lines: Vec<(Vec2, Vec2, f32)> = w.roads.alive_segments().filter(|(_, s)| s.tunnel && s.is_street() && s.walkable()).map(|(sid, s)| {
        let (a, b) = w.roads.segment_points(sid);
        (a, b, s.half_width() + 3.0)
    }).collect();
    let census = |w: &World, label: &str, lines: &[(Vec2, Vec2, f32)]| {
        // People out walking or riding: on a closed tunnel's line, above
        // ground (not drawn in a tunnel); walkers on a leg off the graph.
        let (mut on_closed, mut on_closed_above, mut off_graph, mut walkers, mut riders) = (0, 0, 0, 0, 0);
        for c in w.citizens.values() {
            let Activity::Traveling { path, idx, .. } = &c.activity else { continue };
            if c.inside.is_some() || *idx >= path.len() || !matches!(c.mode, TravelMode::Walk | TravelMode::Bike) {
                continue;
            }
            if c.mode == TravelMode::Walk { walkers += 1 } else { riders += 1 }
            let from = if *idx > 0 { path[*idx - 1] } else { c.pos };
            let to = path[*idx];
            let dir = ((to - from).length() > 0.5).then(|| (to - from).normalize());
            if on_line(lines, c.pos, dir) {
                on_closed += 1;
                if !w.citizen_in_tunnel(c) {
                    on_closed_above += 1;
                }
            }
            if c.mode == TravelMode::Walk && *idx > 0 && *idx + 1 < path.len() && !w.leg_on_walk_graph(from, to) {
                off_graph += 1;
            }
        }
        println!("{label}: walkers {walkers} riders {riders} | on a Cars-only tunnel's line {on_closed} (above ground {on_closed_above}) | walkers on a leg off the walk graph {off_graph}");
        (on_closed, on_closed_above, off_graph)
    };
    if let Some(p) = flag("--near") {
        for (sid, s) in w.roads.alive_segments() {
            let (a, b) = w.roads.segment_points(sid);
            if nd_sim::geom::project_on_segment(p, a, b).1.distance(p) < 30.0 {
                println!("  seg {} {:?} {}+{} tunnel {} bridge {} walkable {} levels {:.1}/{:.1} {:?}->{:?}", sid.0, s.kind, s.lanes_fwd, s.lanes_bwd, s.tunnel, s.bridge, s.walkable(), w.roads.node(s.a).level, w.roads.node(s.b).level, a, b);
            }
        }
        for (i, n) in w.walk.nodes.iter().enumerate() {
            for e in &w.walk.adj[i] {
                let q = w.walk.nodes[e.to as usize].pos;
                if (i as u32) < e.to && nd_sim::geom::project_on_segment(p, n.pos, q).1.distance(p) < 12.0 {
                    println!("  walk edge {}->{} {:?}->{:?} interior {} park {} cross {} lot {:?}/{:?} levels {}/{}", i, e.to, n.pos, q, e.interior, e.park, e.cross, n.lot, w.walk.nodes[e.to as usize].lot, n.level, w.walk.nodes[e.to as usize].level);
                }
            }
        }
        for (id, l) in w.lots.iter() {
            if l.contains(p) {
                println!("  in lot {:?} use {:?} building {:?}", id, l.land_use, l.building.map(|b| (w.buildings[b].name.clone(), w.buildings[b].land_use)));
            }
        }
    }
    set_surface(&w);
    census(&w, "at load", &closed_tunnels(&w));
    if args.iter().any(|a| a == "--detail") {
        let lines = closed_tunnels(&w);
        let mut n = 0;
        for (id, c) in w.citizens.iter() {
            let Activity::Traveling { path, idx, .. } = &c.activity else { continue };
            if c.inside.is_some() || *idx >= path.len() || !matches!(c.mode, TravelMode::Walk | TravelMode::Bike) {
                continue;
            }
            let (f, t) = (if *idx > 0 { path[*idx - 1] } else { c.pos }, path[*idx]);
            if !on_line(&lines, c.pos, ((t - f).length() > 0.5).then(|| (t - f).normalize())) {
                continue;
            }
            n += 1;
            if n > 12 {
                continue;
            }
            let from = if *idx > 0 { path[*idx - 1] } else { c.pos };
            let rest_on = path[*idx..].windows(2).filter(|l| w.leg_on_walk_graph(l[0], l[1])).count();
            println!("  {:?} {} {:?} pos {:?} leg {:?}->{:?} on graph {} rest legs {} on graph {} | trip started {} min ago, way height {:?}", id, c.name, c.mode, c.pos, from, path[*idx], w.leg_on_walk_graph(from, path[*idx]), path.len() - *idx, rest_on, w.clock.tick.saturating_sub(c.commute.started), w.walker_way_height(c, c.pos));
        }
    }
    // Who walks or rides along the open walkable tunnels now (before).
    let mut on_open = 0;
    for c in w.citizens.values() {
        if c.inside.is_none() && matches!(c.mode, TravelMode::Walk | TravelMode::Bike) && matches!(c.activity, Activity::Traveling { .. }) && on_line(&open_lines, c.pos, None) {
            on_open += 1;
        }
    }
    println!("on a walkable tunnel's line at load: {on_open}");
    if let Some(p) = flag("--mixed") {
        let pick = w.master.gestures.iter().filter_map(|(id, g)| match g {
            Gesture::Road { points, elevation, .. } if elevation.iter().any(|l| *l < 0.0) => Some((*id, points.windows(2).map(|s| nd_sim::geom::project_on_segment(p, s[0], s[1]).1.distance(p)).fold(f32::INFINITY, f32::min))),
            _ => None,
        }).min_by(|a, b| a.1.total_cmp(&b.1));
        let (gid, _) = pick.expect("a tunnel near the point");
        let Some(Gesture::Road { points, lanes_fwd, lanes_bwd, curved, kind, elevation, .. }) = w.gesture(gid) else { panic!() };
        w.set_gesture(gid, Gesture::Road { points, lanes_fwd, lanes_bwd, curved, kind, elevation, car_only: Some(false) }, true);
        let r = w.try_implement();
        println!("set gesture {} to Mixed: {:?}", gid.0, r);
        let below = w.walk.nodes.iter().filter(|n| n.level < 0.0 && n.pos.distance(p) < 150.0).count();
        println!("  walk nodes below ground within 150 m: {below}");
    }
    let mut m = RuleBasedMind::default();
    if let Some(h) = args.iter().position(|a| a == "--prehours").and_then(|i| args.get(i + 1)).and_then(|s| s.parse::<u64>().ok()) {
        let open: Vec<(Vec2, Vec2, f32)> = w.roads.alive_segments().filter(|(_, s)| s.tunnel && s.is_street() && s.walkable()).map(|(sid, s)| {
            let (a, b) = w.roads.segment_points(sid);
            (a, b, s.half_width() + 3.0)
        }).collect();
        for k in 0..h * 60 {
            w.tick(&mut m);
            if k % 60 == 59 {
                let mut n = (0, 0);
                for c in w.citizens.values() {
                    let Activity::Traveling { path, idx, .. } = &c.activity else { continue };
                    if c.inside.is_none() && *idx < path.len() && matches!(c.mode, TravelMode::Walk | TravelMode::Bike) && on_line(&open, c.pos, None) {
                        n.0 += 1;
                        n.1 += w.citizen_in_tunnel(c) as u32;
                        if !w.citizen_in_tunnel(c) && k / 60 + 1 == h && args.iter().any(|a| a == "--detail") {
                            let from = if *idx > 0 { path[*idx - 1] } else { c.pos };
                            println!("    not in the bore: {:?} pos {:?} leg {:?}->{:?} levels {}/{} on graph {} idx {}/{} way height {:?}", c.mode, c.pos, from, path[*idx], w.walk.level_at_node(from), w.walk.level_at_node(path[*idx]), w.leg_on_walk_graph(from, path[*idx]), idx, path.len(), w.walker_way_height(c, c.pos));
                        }
                    }
                }
                println!("  pre-run hour {}: on a walkable tunnel's line {} (drawn in the tunnel {})", k / 60 + 1, n.0, n.1);
            }
        }
    }
    if let Some(p) = flag("--carsonly") {
        let pick = w.master.gestures.iter().filter_map(|(id, g)| match g {
            Gesture::Road { points, elevation, .. } if elevation.iter().any(|l| *l < 0.0) => Some((*id, points.windows(2).map(|s| nd_sim::geom::project_on_segment(p, s[0], s[1]).1.distance(p)).fold(f32::INFINITY, f32::min))),
            _ => None,
        }).min_by(|a, b| a.1.total_cmp(&b.1));
        let (gid, _) = pick.expect("a tunnel near the point");
        let Some(Gesture::Road { points, lanes_fwd, lanes_bwd, curved, kind, elevation, .. }) = w.gesture(gid) else { panic!() };
        let tick = Instant::now();
        w.set_gesture(gid, Gesture::Road { points, lanes_fwd, lanes_bwd, curved, kind, elevation, car_only: Some(true) }, true);
        let r = w.try_implement();
        println!("set gesture {} to Cars only: {:?} ({:.1}s)", gid.0, r, tick.elapsed().as_secs_f32());
        census(&w, "right after", &closed_tunnels(&w));
    }
    let lines = closed_tunnels(&w);
    // Long trips: car id -> (kind, longest minutes, wait reason).
    let mut long: HashMap<nd_sim::traffic::CarId, (String, u64, String)> = HashMap::new();
    let mut deliveries_seen: HashSet<nd_sim::traffic::CarId> = HashSet::new();
    // Car id -> (first seen at, last position, metres driven).
    let mut odo: HashMap<nd_sim::traffic::CarId, (Vec2, Vec2, f32)> = HashMap::new();
    let mut delivery_starts: BTreeMap<u64, u32> = BTreeMap::new();
    let (mut worst_closed, mut worst_above, mut worst_off) = (0, 0, 0);
    let mut tick_secs = 0.0f64;
    let mut ticks = 0u64;
    for d in 1..=days {
        let day_t = Instant::now();
        for k in 0..1440u64 {
            let t = Instant::now();
            w.tick(&mut m);
            tick_secs += t.elapsed().as_secs_f64();
            ticks += 1;
            if k % 10 == 0 {
                let now = w.clock.tick;
                odo.retain(|id, _| w.traffic.cars.contains_key(*id));
                for (id, c) in w.traffic.cars.iter() {
                    let e = odo.entry(id).or_insert((c.pos, c.pos, 0.0));
                    e.2 += e.1.distance(c.pos);
                    e.1 = c.pos;
                    let kind = kind_of(&w, c);
                    if kind.starts_with("delivery/") && deliveries_seen.insert(id) {
                        *delivery_starts.entry(w.clock.hour()).or_default() += 1;
                    }
                    if c.drive.trip_start > 0 && now.saturating_sub(c.drive.trip_start) > 120 {
                        let mins = now.saturating_sub(c.drive.trip_start);
                        let (first, last, metres) = odo[&id];
                        let class = if metres < 500.0 {
                            "stuck"
                        } else if metres > 3.0 * first.distance(last).max(1000.0) {
                            "circling"
                        } else {
                            "slow"
                        };
                        let e = long.entry(id).or_insert((kind.clone(), 0, String::new()));
                        if mins > e.1 {
                            *e = (kind, mins, class.to_string());
                        }
                    }
                }
            }
            if k % 30 == 0 {
                let (a, b, c) = census_quiet(&w, &lines);
                worst_closed = worst_closed.max(a);
                worst_above = worst_above.max(b);
                worst_off = worst_off.max(c);
            }
        }
        println!("day {d} done: population {} treasury {:.0} cars on road {} | {:.0}s", w.citizens.len(), w.economy.treasury, w.traffic.cars.len(), day_t.elapsed().as_secs_f32());
        census(&w, "  end of day", &lines);
    }
    println!("tick time mean {:.1} ms", 1000.0 * tick_secs / ticks.max(1) as f64);
    println!("worst half-hourly sample: on a Cars-only tunnel's line {worst_closed} (above ground {worst_above}), walkers off the walk graph {worst_off}");
    let mut by: BTreeMap<String, (u32, u64, BTreeMap<String, u32>)> = BTreeMap::new();
    for (k, mins, why) in long.values() {
        let e = by.entry(k.clone()).or_default();
        e.0 += 1;
        e.1 = e.1.max(*mins);
        *e.2.entry(why.clone()).or_default() += 1;
    }
    println!("cars on a trip over 2 h at some point (distinct), by kind: total {}", long.len());
    for (k, (n, worst, why)) in &by {
        println!("  {k}: {n} (longest {} min) stuck/circling/slow {:?}", worst, why);
    }
    let still: Vec<_> = w.traffic.cars.iter().filter(|(_, c)| kind_of(&w, c).starts_with("delivery/")).map(|(_, c)| w.clock.tick.saturating_sub(c.drive.trip_start)).collect();
    let circling = still.iter().filter(|m| **m > 120).count();
    println!("deliveries seen on the road {}, finished {}, still on the road {} (over 2 h: {circling})", deliveries_seen.len(), deliveries_seen.len() - still.len(), still.len());
    println!("deliveries setting off by hour: {:?}", delivery_starts);
    let on_order = w.vehicles.cars.iter().filter(|(_, c)| c.dealer.is_none() && c.spot().is_some_and(|s| s.kind == nd_sim::ParkKind::Dealer && s.building.is_none())).count();
    println!("cars on order out of town now: {on_order}; bought out of town in total {:?}", w.vehicles.stats.events_total.get("bought_out_of_town"));
    println!("final: population {} treasury {:.0}", w.citizens.len(), w.economy.treasury);
}

fn census_quiet(w: &World, lines: &[(Vec2, Vec2, f32)]) -> (u32, u32, u32) {
    let (mut a, mut b, mut o) = (0, 0, 0);
    for c in w.citizens.values() {
        let Activity::Traveling { path, idx, .. } = &c.activity else { continue };
        if c.inside.is_some() || *idx >= path.len() || !matches!(c.mode, TravelMode::Walk | TravelMode::Bike) {
            continue;
        }
        let from = if *idx > 0 { path[*idx - 1] } else { c.pos };
        let to = path[*idx];
        let dir = ((to - from).length() > 0.5).then(|| (to - from).normalize());
        if on_line(lines, c.pos, dir) {
            a += 1;
            if !w.citizen_in_tunnel(c) {
                b += 1;
            }
        }
        if c.mode == TravelMode::Walk && *idx > 0 && *idx + 1 < path.len() && !w.leg_on_walk_graph(from, to) {
            o += 1;
        }
    }
    (a, b, o)
}
