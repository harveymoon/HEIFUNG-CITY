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
                println!("tunnel gesture {} {:?} {}+{} use {:?} car_only {:?} points {:?} levels {:?}", id.0, kind, lanes_fwd, lanes_bwd, nd_sim::roads::WaySpec::new(*kind, *lanes_fwd, *lanes_bwd, *car_only).road_use(), car_only, points, elevation);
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
            if c.mode == TravelMode::Walk && *idx > 0 && *idx + 1 < path.len() && leg_off_graph(w, from, to) {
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
    let det = args.iter().any(|a| a == "--detail");
    prof_line("load");
    moves(&w, "reroutes at load", det); // BRANCH
    census(&w, "at load", &closed_tunnels(&w));
    off_way_detail(&w, "at load");
    if det {
        let nearest = |x: Vec2| w.walk.nodes.iter().map(|n| n.pos.distance(x)).fold(f32::INFINITY, f32::min);
        let mut n = 0;
        for (id, c) in w.citizens.iter() {
            let Activity::Traveling { path, idx, .. } = &c.activity else { continue };
            if c.inside.is_some() || c.mode != TravelMode::Walk || *idx == 0 || *idx + 1 >= path.len() || !leg_off_graph(&w, path[*idx - 1], path[*idx]) {
                continue;
            }
            n += 1;
            if n <= 12 {
                let (f, t) = (path[*idx - 1], path[*idx]);
                let rest = path[*idx..].windows(2).filter(|l| !w.leg_on_walk_graph(l[0], l[1])).count();
                println!("    off graph: {:?} pos ({:.0},{:.0}) leg ({:.1},{:.1})->({:.1},{:.1}) nearest node {:.2}/{:.2} m; legs left {} of them off {} | trip {} min", id, c.pos.x, c.pos.y, f.x, f.y, t.x, t.y, nearest(f), nearest(t), path.len() - *idx, rest, w.clock.tick.saturating_sub(c.commute.started));
            }
        }
    }
    if args.iter().any(|a| a == "--detail") {
        detail(&w, "at load");
    }
    if false {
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
        w.peds.closed_way_moves.clear(); // BRANCH
        prof_line("before the edit");
        w.set_gesture(gid, Gesture::Road { points, lanes_fwd, lanes_bwd, curved, kind, elevation, car_only: Some(true) }, true);
        let r = w.try_implement();
        println!("set gesture {} to Cars only: {:?} ({:.1}s)", gid.0, r, tick.elapsed().as_secs_f32());
        prof_line("the Cars-only edit");
        moves(&w, "reroutes on the Cars-only edit", det); // BRANCH
        census(&w, "right after", &closed_tunnels(&w));
        off_way_detail(&w, "right after");
    }
    let lines = closed_tunnels(&w);
    // Long trips: car id -> (kind, longest minutes, wait reason).
    let mut long: HashMap<nd_sim::traffic::CarId, (String, u64, String)> = HashMap::new();
    let mut deliveries_seen: HashSet<nd_sim::traffic::CarId> = HashSet::new();
    // Car id -> (first seen at, last position, metres driven).
    let mut odo: HashMap<nd_sim::traffic::CarId, (Vec2, Vec2, f32)> = HashMap::new();
    let mut delivery_starts: BTreeMap<u64, u32> = BTreeMap::new();
    let (mut worst_closed, mut worst_above, mut worst_off) = (0, 0, 0);
    // Deliveries tracked every tick: car -> (first seen, hunting since,
    // last seen, metres, last pos).
    let mut dl: HashMap<nd_sim::traffic::CarId, (u64, Option<u64>, u64, f32, Vec2)> = HashMap::new();
    // Finished: (minutes on the road, minutes hunting, km, placed by the rule).
    let mut dl_done: Vec<(u64, u64, f32, bool)> = Vec::new();
    let mut placed_prev = placed_by_rule(&w);
    let groups = tunnel_of(&w);
    let mut worst_off_way = (0u32, 0u32, 0u32, String::new());
    let mut tick_secs = 0.0f64;
    let mut ticks = 0u64;
    for d in 1..=days {
        let day_t = Instant::now();
        for k in 0..1440u64 {
            let t = Instant::now();
            w.tick(&mut m);
            tick_secs += t.elapsed().as_secs_f64();
            ticks += 1;
            {
                let now = w.clock.tick;
                let placed = placed_by_rule(&w);
                let mut newly_placed = placed.saturating_sub(placed_prev);
                placed_prev = placed;
                let gone: Vec<nd_sim::traffic::CarId> = dl.keys().copied().filter(|id| !w.traffic.cars.contains_key(*id)).collect();
                let mut gone_sorted = gone;
                gone_sorted.sort_by_key(|id| dl[id].0);
                for id in gone_sorted {
                    let (first, hunt, _, m, _) = dl.remove(&id).unwrap();
                    let by_rule = newly_placed > 0 && now.saturating_sub(first) > 100;
                    if by_rule {
                        newly_placed -= 1;
                    }
                    dl_done.push((now.saturating_sub(first), hunt.map_or(0, |h| now.saturating_sub(h)), m / 1000.0, by_rule));
                }
                for (id, c) in w.traffic.cars.iter() {
                    let hunting = !matches!(c.errand, Errand::Deliver);
                    if c.errand == Errand::Deliver || dl.contains_key(&id) {
                        let e = dl.entry(id).or_insert((now, None, now, 0.0, c.pos));
                        e.3 += e.4.distance(c.pos);
                        e.4 = c.pos;
                        e.2 = now;
                        if hunting && e.1.is_none() {
                            e.1 = Some(now);
                        }
                    }
                }
            }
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
                let (ow, orr, oi, oby) = off_way_census(&w, &groups);
                if ow + orr > worst_off_way.0 + worst_off_way.1 {
                    worst_off_way = (ow, orr, oi, format!("day {d} {:02}:{:02} by tunnel {oby:?}", w.clock.hour(), w.clock.minute_of_day() % 60));
                    if det {
                        off_way_detail(&w, "  new worst (tightened)");
                    }
                }
            }
        }
        let ty = &w.vehicles.stats.trips_yesterday;
        let total: u32 = ty.iter().sum();
        println!("day {d} trips by mode (yesterday's count) walk {} bike {} bus {} train {} car {} subway {} taxi {} ferry {} cable {} | car share {:.1}%", ty[0], ty[1], ty[2], ty[3], ty[4], ty[5], ty[6], ty[7], ty[8], 100.0 * ty[4] as f32 / total.max(1) as f32);
        println!("day {d} done: population {} treasury {:.0} cars on road {} | {:.0}s", w.citizens.len(), w.economy.treasury, w.traffic.cars.len(), day_t.elapsed().as_secs_f32());
        census(&w, "  end of day", &lines);
        off_way_detail(&w, "  end of day");
    }
    println!("tick time mean {:.1} ms", 1000.0 * tick_secs / ticks.max(1) as f64);
    prof_line("the run");
    println!("worst half-hourly sample (tightened): over a closed tunnel on no way: walkers {} riders {} (idx 0: {}) at {}", worst_off_way.0, worst_off_way.1, worst_off_way.2, worst_off_way.3);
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
    {
        let n = dl_done.len();
        let placed = dl_done.iter().filter(|x| x.3).count();
        let mut mins: Vec<u64> = dl_done.iter().filter(|x| !x.3).map(|x| x.0).collect();
        mins.sort();
        let q = |v: &Vec<u64>, f: f32| v.get(((v.len() as f32 * f) as usize).min(v.len().saturating_sub(1))).copied().unwrap_or(0);
        let over2 = mins.iter().filter(|m| **m > 120).count();
        let hunt_over: Vec<&(u64, u64, f32, bool)> = dl_done.iter().filter(|x| !x.3 && x.0 > 120).collect();
        let mean_hunt = hunt_over.iter().map(|x| x.1 as f32).sum::<f32>() / hunt_over.len().max(1) as f32;
        let mean_drive = hunt_over.iter().map(|x| (x.0 - x.1) as f32).sum::<f32>() / hunt_over.len().max(1) as f32;
        let mean_km = hunt_over.iter().map(|x| x.2).sum::<f32>() / hunt_over.len().max(1) as f32;
        println!("deliveries ended on the road (tracked every tick): {n}; parked on their own {} (minutes on the road median {} p90 {} max {}; over 2 h {over2}: of those mean {mean_drive:.0} min driving in, {mean_hunt:.0} min looking for a space, {mean_km:.1} km); placed near the home by the overdue rule {placed}", n - placed, q(&mins, 0.5), q(&mins, 0.9), mins.last().copied().unwrap_or(0));
        let placed_ever = placed_by_rule(&w); // BRANCH
        let arrived_ever = w.vehicles.stats.deliveries_arrived_total; // BRANCH
        println!("counters: deliveries parked on their own {arrived_ever}, left near the home by the overdue rule {placed_ever}; service vehicles overdue (circling) taken off {}", w.driving.watchdog_overdue_total); // BRANCH
        println!("walkers and riders sent on off closed ways in the run: {}", w.peds.closed_way_reroutes_total); // BRANCH
    }
    let still: Vec<_> = w.traffic.cars.iter().filter(|(_, c)| kind_of(&w, c).starts_with("delivery/")).map(|(_, c)| w.clock.tick.saturating_sub(c.drive.trip_start)).collect();
    let circling = still.iter().filter(|m| **m > 120).count();
    println!("deliveries seen on the road {}, finished {}, still on the road {} (over 2 h: {circling})", deliveries_seen.len(), deliveries_seen.len() - still.len(), still.len());
    println!("deliveries setting off by hour: {:?}", delivery_starts);
    let on_order = w.vehicles.cars.iter().filter(|(_, c)| c.dealer.is_none() && c.spot().is_some_and(|s| s.kind == nd_sim::ParkKind::Dealer && s.building.is_none())).count();
    println!("cars on order out of town now: {on_order}; bought out of town in total {:?}", w.vehicles.stats.events_total.get("bought_out_of_town"));
    println!("final: population {} treasury {:.0}", w.citizens.len(), w.economy.treasury);
}

/// Why someone on a Cars-only tunnel's line (the probe's measure) was not
/// caught by the sim's own test (`closed_way_along`): its reach, its
/// direction test or an open way there; and whether they are on a real
/// way (a walk-graph leg at the surface, an open street) or off every way.
fn why(w: &World, c: &nd_sim::citizens::Citizen) -> Option<(String, u32, String)> {
    let Activity::Traveling { path, idx, .. } = &c.activity else { return None };
    if c.inside.is_some() || *idx >= path.len() || !matches!(c.mode, TravelMode::Walk | TravelMode::Bike) {
        return None;
    }
    let from = if *idx > 0 { path[*idx - 1] } else { c.pos };
    let to = path[*idx];
    let dir = ((to - from).length() > 0.5).then(|| (to - from).normalize());
    let lines = closed_tunnels(w);
    if !on_line(&lines, c.pos, dir) || w.citizen_in_tunnel(c) {
        return None;
    }
    let p = c.pos;
    // The nearest closed tunnel segment along them.
    let mut best: Option<(f32, nd_sim::roads::SegmentId, f32, f32)> = None;
    for (sid, s) in w.roads.alive_segments() {
        if !(s.tunnel && s.is_street() && !s.walkable()) {
            continue;
        }
        let (a, b) = w.roads.segment_points(sid);
        let d = nd_sim::geom::project_on_segment(p, a, b).1.distance(p);
        let dot = dir.map_or(1.0, |d| d.dot((b - a).normalize_or_zero()).abs());
        if d <= s.half_width() + 3.0 && dot > 0.8 && best.is_none_or(|bb| d < bb.0) {
            best = Some((d, sid, s.half_width(), dot));
        }
    }
    let (d, sid, hw, dot) = best?;
    // How deep the bore is under them (node levels along the segment).
    let depth = {
        let s = w.roads.segment(sid);
        let (a, b) = w.roads.segment_points(sid);
        let (t, _) = nd_sim::geom::project_on_segment(p, a, b);
        let (la, lb) = (w.roads.node(s.a).level, w.roads.node(s.b).level);
        la + (lb - la) * t
    };
    let hwy = w.roads.segment(sid).is_motorway();
    let reach = hw + nd_sim::zoning::SIDEWALK + 0.5;
    let mut open = Vec::new();
    for o in w.roads.segments_near(p, 16.0) {
        let s = w.roads.segment(o);
        if s.is_rail() || !s.walkable() {
            continue;
        }
        let (a, b) = w.roads.segment_points(o);
        let od = nd_sim::geom::project_on_segment(p, a, b).1.distance(p);
        let odot = dir.map_or(1.0, |d| d.dot((b - a).normalize_or_zero()).abs());
        let oreach = s.half_width() + if s.is_street() { nd_sim::zoning::SIDEWALK } else { 0.0 } + 1.0;
        if odot >= 0.7 && od <= oreach {
            open.push(format!("{}{}{} d{:.1}", o.0, if s.tunnel { "T" } else { "" }, if s.is_street() { "s" } else { "p" }, od));
        }
    }
    let on_graph = w.leg_on_walk_graph(from, to);
    let cause = if d > reach {
        "beyond reach"
    } else if dot < 0.9 {
        "direction"
    } else if !open.is_empty() {
        "open way there"
    } else {
        "caught?"
    };
    let way = match (c.mode, on_graph) {
        (TravelMode::Walk, true) => "walk-graph leg",
        (TravelMode::Walk, false) => "walker OFF graph",
        (_, true) => "rider on walk graph",
        _ => "rider leg",
    };
    let deep = if depth > -2.0 { "portal" } else { "deep" };
    let line = format!("{deep} {:.1}m {} {:?} pos ({:.0},{:.0}) leg ({:.0},{:.0})->({:.0},{:.0}) idx {}/{} tunnel seg {} d {:.1} reach {:.1} dot {:.2} | {cause} | {way} | open {:?} | way height {:?} | trip {} min", depth, if hwy { "hwy" } else { "street" }, c.mode, p.x, p.y, from.x, from.y, to.x, to.y, idx, path.len(), sid.0, d, reach, dot, open, w.walker_way_height(c, p), w.clock.tick.saturating_sub(c.commute.started));
    let _ = hwy;
    Some((format!("{deep}/{:?}/{way}/{}/{cause}", c.mode, if *idx == 0 { "idx0" } else { "on" }), sid.0 as u32, line))
}

// BRANCH-BEGIN
/// The last walk-graph rebuild's reroutes off closed ways: how many, how
/// far they were moved, and (with --detail) each one moved far.
fn moves(w: &World, label: &str, detail: bool) {
    let m = &w.peds.closed_way_moves;
    let mut by: BTreeMap<String, (u32, f32, f32)> = BTreeMap::new();
    let mut far = Vec::new();
    for mv in m {
        let way = match mv.way {
            None => "closed leg ahead".to_string(),
            Some(sid) => {
                let s = w.roads.segment(sid);
                format!("on a closed {}{}", if s.tunnel { "tunnel " } else { "" }, if s.is_motorway() { "highway/ramp" } else { "street" })
            }
        };
        let k = format!("v{} {} {way}{}{}", mv.version, if mv.bike { "rider" } else { "walker" }, if mv.edge_gone { " (leg off the new graph)" } else { "" }, if mv.stopped { " (stopped)" } else { "" });
        let d = mv.from.distance(mv.to);
        let e = by.entry(k).or_default();
        e.0 += 1;
        e.1 += d;
        e.2 = e.2.max(d);
        if d > 20.0 {
            far.push((d, mv));
        }
    }
    println!("{label}: sent on by an open way {} ({} moved over 20 m, {} stopped); by kind (count, mean m moved, most m) {:?}", m.len(), far.len(), m.iter().filter(|m| m.stopped).count(), by.iter().map(|(k, v)| (k.clone(), v.0, (v.1 / v.0.max(1) as f32).round(), v.2.round())).collect::<Vec<_>>());
    if detail {
        // Legs ahead off the new graph: are both ends nodes of it, joined?
        let mut shown = 0;
        for mv in m.iter().filter(|m| m.edge_gone) {
            let (p, q) = mv.leg;
            let ip = w.walk.nodes.iter().position(|n| n.pos == p);
            let iq = w.walk.nodes.iter().position(|n| n.pos == q);
            let adj = match (ip, iq) { (Some(a), Some(b)) => w.walk.adj[a].iter().any(|e| e.to as usize == b), _ => false };
            let near_p = w.walk.nodes.iter().map(|n| n.pos.distance(p)).fold(f32::INFINITY, f32::min);
            let near_q = w.walk.nodes.iter().map(|n| n.pos.distance(q)).fold(f32::INFINITY, f32::min);
            let near = |x: Vec2| -> Vec<u32> { (0..w.walk.nodes.len() as u32).filter(|&i| w.walk.nodes[i as usize].pos.distance(x) <= 0.5).collect() };
            let edge = |p: Vec2, q: Vec2| -> (bool, String) {
                let to = near(q);
                let len = p.distance(q);
                let u = (q - p) / len;
                let along = |x: Vec2| (x - p).dot(u);
                let off = |x: Vec2| (x - p - u * along(x)).length();
                let mut log = format!("near p {:?} near q {:?};", near(p), to);
                for a in near(p) {
                    let mut at = a;
                    for _ in 0..32 {
                        let here = along(w.walk.nodes[at as usize].pos);
                        if to.contains(&at) || here >= len - 0.5 {
                            return (true, log);
                        }
                        let nb: Vec<(u32, f32, f32)> = w.walk.adj[at as usize].iter().map(|e| { let np = w.walk.nodes[e.to as usize].pos; (e.to, off(np), along(np)) }).collect();
                        log += &format!(" at {at} here {here:.2} nb {nb:?};");
                        let next = nb.iter().filter(|x| x.1 <= 0.5 && x.2 > here + 1e-3).min_by(|x, y| x.2.total_cmp(&y.2)).map(|x| x.0);
                        match next { Some(n) => at = n, None => break }
                    }
                }
                (false, log)
            };
            let (ok, log) = edge(p, q);
            println!("      edge() on the final graph: {ok} {}", &log[..log.len().min(600)]);
            println!("    leg off graph v{} {:?}: ({:.2},{:.2})->({:.2},{:.2}) len {:.1} | now nodes {:?}/{:?} joined {adj} | nearest node {:.2}/{:.2} m", mv.version, mv.id, p.x, p.y, q.x, q.y, p.distance(q), ip, iq, near_p, near_q);
            shown += 1;
            if shown >= 12 {
                break;
            }
        }
        for (d, mv) in far.iter().take(30) {
            let s = mv.way.map(|sid| {
                let s = w.roads.segment(sid);
                let (a, b) = w.roads.segment_points(sid);
                let (t, q) = nd_sim::geom::project_on_segment(mv.from, a, b);
                let (la, lb) = (w.roads.node(s.a).level, w.roads.node(s.b).level);
                format!("seg {} tunnel {} motorway {} hw {:.1} d {:.1} depth {:.1}", sid.0, s.tunnel, s.is_motorway(), s.half_width(), q.distance(mv.from), la + (lb - la) * t)
            });
            let dir = (mv.leg.1 - mv.leg.0).normalize_or_zero();
            let near: Vec<String> = w.roads.segments_near(mv.from, 20.0).into_iter().filter(|&o| !w.roads.segment(o).is_rail()).map(|o| {
                let g = w.roads.segment(o);
                let (a, b) = w.roads.segment_points(o);
                format!("{}{}{}{} d{:.1} dot{:.2}", o.0, if g.tunnel { "T" } else { "" }, if g.walkable() { "w" } else { "x" }, if g.is_motorway() { "H" } else { "" }, nd_sim::geom::project_on_segment(mv.from, a, b).1.distance(mv.from), dir.dot((b - a).normalize_or_zero()).abs())
            }).collect();
            println!("    {:?} {} {:.0} m ({:.0},{:.0})->({:.0},{:.0}) leg ({:.0},{:.0})->({:.0},{:.0}) {:?} | ways near {:?}", mv.id, if mv.bike { "rider" } else { "walker" }, d, mv.from.x, mv.from.y, mv.to.x, mv.to.y, mv.leg.0.x, mv.leg.0.y, mv.leg.1.x, mv.leg.1.y, s, near);
        }
    }
}

// BRANCH-END

fn detail(w: &World, label: &str) {
    let mut by: BTreeMap<String, u32> = BTreeMap::new();
    let mut by_seg: BTreeMap<u32, u32> = BTreeMap::new();
    let mut lines = Vec::new();
    for (id, c) in w.citizens.iter() {
        if let Some((k, seg, l)) = why(w, c) {
            *by.entry(k).or_default() += 1;
            *by_seg.entry(seg).or_default() += 1;
            lines.push(format!("    {:?} {} {l}", id, c.name));
        }
    }
    println!("{label}: above ground on a Cars-only tunnel's line by mode/way/cause {:?}; by tunnel segment {:?}", by, by_seg);
    for l in lines.iter().take(40) {
        println!("{l}");
    }
}

/// With the `profile` feature: the time spent rerouting walkers and riders
/// off closed ways (and laying the walk graph) since the last call.
fn prof_line(label: &str) {
    #[cfg(feature = "profile")]
    {
        let t = nd_sim::prof::take();
        let show: Vec<String> = t.iter().filter(|(k, _)| k.contains("closed_ways") || k.contains("walk_graph") || k.contains("implement")).map(|(k, e)| format!("{k}: {} calls, {:.1} ms total, {:.1} ms most", e.calls, e.total * 1000.0, e.max * 1000.0)).collect();
        println!("prof ({label}): {show:?}");
    }
    #[cfg(not(feature = "profile"))]
    let _ = label;
}

/// The tightened measure: someone out walking or riding, above ground,
/// right over a Cars-only tunnel (or a highway tunnel), going along it,
/// on no way at the surface (not within the corridor of an open street
/// or path, whatever its direction; a walker not on a leg of the walk
/// graph): someone drawn walking or riding over the ground along the
/// bore. Returns (rider, at the start of a leg from where they stood
/// (idx 0), the tunnel segment).
fn off_way(w: &World, c: &nd_sim::citizens::Citizen) -> Option<(bool, bool, u32)> {
    let Activity::Traveling { path, idx, .. } = &c.activity else { return None };
    if c.inside.is_some() || *idx >= path.len() || !matches!(c.mode, TravelMode::Walk | TravelMode::Bike) {
        return None;
    }
    let from = if *idx > 0 { path[*idx - 1] } else { c.pos };
    let to = path[*idx];
    if w.citizen_in_tunnel(c) || w.leg_raised(from, to) {
        return None;
    }
    if c.mode == TravelMode::Walk && !leg_off_graph(w, from, to) {
        return None;
    }
    let p = c.pos;
    let dir = ((to - from).length() > 6.0).then(|| (to - from).normalize());
    let mut best: Option<(f32, u32)> = None;
    for sid in w.roads.segments_near(p, 24.0) {
        let s = w.roads.segment(sid);
        if !(s.tunnel && s.is_street() && !s.walkable()) {
            continue;
        }
        let (a, b) = w.roads.segment_points(sid);
        let d = nd_sim::geom::project_on_segment(p, a, b).1.distance(p);
        if d <= s.half_width() + 1.0 && dir.is_none_or(|d| d.dot((b - a).normalize_or_zero()).abs() > 0.9) && best.is_none_or(|bb| d < bb.0) {
            best = Some((d, sid.0));
        }
    }
    let (_, seg) = best?;
    let on_open = w.roads.segments_near(p, 24.0).into_iter().any(|o| {
        let s = w.roads.segment(o);
        if s.is_rail() || s.tunnel || !s.walkable() {
            return false;
        }
        let (a, b) = w.roads.segment_points(o);
        nd_sim::geom::project_on_segment(p, a, b).1.distance(p) <= s.half_width() + if s.is_street() { nd_sim::zoning::SIDEWALK } else { 0.0 } + 1.0
    });
    (!on_open).then_some((c.mode == TravelMode::Bike, *idx == 0, seg))
}

/// Closed tunnel segments grouped into tunnels (joined end to end), by
/// the lowest segment id in each.
fn tunnel_of(w: &World) -> HashMap<u32, u32> {
    let closed = |sid: nd_sim::roads::SegmentId| { let s = w.roads.segment(sid); s.tunnel && s.is_street() && !s.walkable() };
    let mut group: HashMap<u32, u32> = HashMap::new();
    let mut ids: Vec<nd_sim::roads::SegmentId> = w.roads.alive_segments().map(|(sid, _)| sid).filter(|&sid| closed(sid)).collect();
    ids.sort_by_key(|s| s.0);
    for start in ids {
        if group.contains_key(&start.0) {
            continue;
        }
        let mut stack = vec![start];
        while let Some(sid) = stack.pop() {
            if group.insert(sid.0, start.0).is_some() {
                continue;
            }
            let s = w.roads.segment(sid);
            for n in [s.a, s.b] {
                for (_, o) in w.roads.neighbors(n) {
                    if closed(o) && !group.contains_key(&o.0) {
                        stack.push(o);
                    }
                }
            }
        }
    }
    group
}

/// The tightened measure over everyone: (walkers, riders, of them at idx 0,
/// by tunnel).
fn off_way_census(w: &World, groups: &HashMap<u32, u32>) -> (u32, u32, u32, BTreeMap<u32, u32>) {
    let (mut wk, mut rd, mut i0) = (0, 0, 0);
    let mut by: BTreeMap<u32, u32> = BTreeMap::new();
    for c in w.citizens.values() {
        if let Some((bike, idx0, seg)) = off_way(w, c) {
            if bike { rd += 1 } else { wk += 1 }
            i0 += idx0 as u32;
            *by.entry(groups.get(&seg).copied().unwrap_or(seg)).or_default() += 1;
        }
    }
    (wk, rd, i0, by)
}

fn off_way_detail(w: &World, label: &str) {
    let groups = tunnel_of(w);
    let (wk, rd, i0, by) = off_way_census(w, &groups);
    println!("{label}: over a closed tunnel, along it, on no way at the surface: walkers {wk} riders {rd} (at the start of a leg from where they stood: {i0}); by tunnel {by:?}");
    let mut n = 0;
    for (id, c) in w.citizens.iter() {
        let Some((_, _, seg)) = off_way(w, c) else { continue };
        n += 1;
        if n > 20 {
            break;
        }
        let Activity::Traveling { path, idx, .. } = &c.activity else { continue };
        let from = if *idx > 0 { path[*idx - 1] } else { c.pos };
        println!("    {:?} {} {:?} pos ({:.0},{:.0}) leg ({:.0},{:.0})->({:.0},{:.0}) idx {}/{} tunnel seg {seg} | trip {} min", id, c.name, c.mode, c.pos.x, c.pos.y, from.x, from.y, path[*idx].x, path[*idx].y, idx, path.len(), w.clock.tick.saturating_sub(c.commute.started));
    }
}

thread_local! {
    static CELLS: std::cell::RefCell<(u64, usize, HashMap<(i32, i32), Vec<u32>>, HashMap<(i32, i32), Vec<(u32, u32)>>)> = std::cell::RefCell::new((u64::MAX, 0, HashMap::new(), HashMap::new()));
}

/// A walker's leg off the walk graph: an end not on a walk node (within
/// 0.5 m: nodes are laid again a hair off as the roads are), or the two
/// not joined there (an edge, or edges along its line). The same test the
/// sim uses (`closed_ways::NodeCells`), copied so the probe builds on main.
fn leg_off_graph(w: &World, p: Vec2, q: Vec2) -> bool {
    CELLS.with(|c| {
        let mut c = c.borrow_mut();
        if c.0 != w.walk.version || c.1 != w.walk.nodes.len() {
            let mut at: HashMap<(i32, i32), Vec<u32>> = HashMap::new();
            for (i, n) in w.walk.nodes.iter().enumerate() {
                at.entry(((n.pos.x / 0.5).floor() as i32, (n.pos.y / 0.5).floor() as i32)).or_default().push(i as u32);
            }
            let mut edges: HashMap<(i32, i32), Vec<(u32, u32)>> = HashMap::new();
            let ec = |v: f32| (v / 16.0).floor() as i32;
            for (i, adj) in w.walk.adj.iter().enumerate() {
                for e in adj {
                    let (a, b) = (w.walk.nodes[i].pos, w.walk.nodes[e.to as usize].pos);
                    let (lo, hi) = (a.min(b), a.max(b));
                    for x in ec(lo.x)..=ec(hi.x) {
                        for y in ec(lo.y)..=ec(hi.y) {
                            edges.entry((x, y)).or_default().push((i as u32, e.to));
                        }
                    }
                }
            }
            *c = (w.walk.version, w.walk.nodes.len(), at, edges);
        }
        let near = |x: Vec2| -> Vec<u32> {
            let (cx, cy) = ((x.x / 0.5).floor() as i32, (x.y / 0.5).floor() as i32);
            let mut v = Vec::new();
            for dx in -1..=1 {
                for dy in -1..=1 {
                    if let Some(l) = c.2.get(&(cx + dx, cy + dy)) {
                        v.extend(l.iter().copied().filter(|&i| w.walk.nodes[i as usize].pos.distance(x) <= 0.5));
                    }
                }
            }
            v
        };
        let (from, to) = (near(p), near(q));
        let len = p.distance(q);
        if len < 1e-3 {
            return false;
        }
        let u = (q - p) / len;
        if from.is_empty() || to.is_empty() {
            // An end not a node: on the graph only if edges run along the
            // leg at both ends and halfway (as the sim tests it).
            let on_edge = |x: Vec2| {
                c.3.get(&((x.x / 16.0).floor() as i32, (x.y / 16.0).floor() as i32)).is_some_and(|l| {
                    l.iter().any(|&(a, b)| {
                        let (a, b) = (w.walk.nodes[a as usize].pos, w.walk.nodes[b as usize].pos);
                        (b - a).normalize_or_zero().dot(u).abs() > 0.99 && nd_sim::geom::project_on_segment(x, a, b).1.distance(x) <= 0.5
                    })
                })
            };
            return ![p, p.lerp(q, 0.5), q].iter().all(|&x| on_edge(x));
        }
        let along = |x: Vec2| (x - p).dot(u);
        let off = |x: Vec2| (x - p - u * along(x)).length();
        let mut stack = from;
        let mut seen: HashSet<u32> = HashSet::new();
        while let Some(at) = stack.pop() {
            if !seen.insert(at) || seen.len() > 48 {
                continue;
            }
            let here = along(w.walk.nodes[at as usize].pos);
            if to.contains(&at) || here >= len - 0.5 {
                return false;
            }
            for e in &w.walk.adj[at as usize] {
                if to.contains(&e.to) {
                    return false;
                }
                let np = w.walk.nodes[e.to as usize].pos;
                if off(np) <= 0.5 && along(np) > here + 1e-3 {
                    stack.push(e.to);
                }
            }
        }
        true
    })
}

fn placed_by_rule(w: &World) -> u32 {
    w.vehicles.stats.deliveries_left_near_home_total // BRANCH
    // MAIN 0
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
        if c.mode == TravelMode::Walk && *idx > 0 && *idx + 1 < path.len() && leg_off_graph(w, from, to) {
            o += 1;
        }
    }
    (a, b, o)
}
