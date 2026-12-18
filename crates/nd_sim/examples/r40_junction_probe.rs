//! [r40-junction] Checks on saved cities (from r39-roads).
//!
//! `cargo run --profile fast -p nd_sim --features probes --example r40_junction_probe -- <cmd> ...`
//! - `bridges <save.ron> [x y r]`: every footbridge whose stairs or deck ends
//!   stand in a street's lanes, and how many do not;
//!   with a point, every footbridge round it.
//! - `turns <save.ron>`: the permitted turns (not U-turns) that sweep more
//!   than 180 degrees, and the entries of roundabouts that turn more than 120.
//! - `water <save.ron>`: built lots whose ground is under the water.
//! - `placed <save.ron> [x y r]`: what stands on a street's asphalt
//!   (`World::placed_on_asphalt`), counted by kind; with a point, listed.

use nd_sim::traffic::LaneKind;
use nd_sim::{Vec2, World};

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args[1] == "testgeo" {
        return testgeo();
    }
    let mut w = World::read_save(&args[2]).expect("load");
    match args[1].as_str() {
        "bridges" => bridges(&w, &args[3..]),
        "turns" => turns(&w),
        "cars" => {
            let (c, r) = (Vec2::new(args[3].parse().unwrap(), args[4].parse().unwrap()), args[5].parse::<f32>().unwrap());
            for (id, car) in w.traffic.cars.iter().filter(|(_, x)| x.pos.distance(c) < r) {
                println!("car {id:?} at ({:.1},{:.1}) v {:.1} hold {:.0} errand {:?} lane {:?} cargo {:?}", car.pos.x, car.pos.y, car.v, car.hold, car.errand, car.route.get(car.idx).map(|l| &w.traffic.net.lanes[*l as usize].kind), car.cargo.is_some());
            }
        }
        "time" => {
            // The cost the edit pays for moving racks off the asphalt.
            let t = std::time::Instant::now();
            for _ in 0..5 {
                w.refresh_bike_racks();
            }
            println!("refresh_bike_racks: {:.1} ms", t.elapsed().as_secs_f64() * 200.0);
            let t = std::time::Instant::now();
            let n = w.placed_on_asphalt().len();
            println!("placed_on_asphalt (all checks, the racks' is part): {:.2} ms, {n}", t.elapsed().as_secs_f64() * 1000.0);
        }
        "trucks" => {
            let (c, r) = (Vec2::new(args[3].parse().unwrap(), args[4].parse().unwrap()), args[5].parse::<f32>().unwrap());
            for (id, t) in w.food_trucks.trucks.iter() {
                if t.last_pos.distance(c) > r && t.place.pitch().is_none_or(|p| p.pos.distance(c) > r) {
                    continue;
                }
                println!("truck {id:?} {:?} {:?} place {:?} last {:?}", t.kind, t.name, t.place, t.last_pos);
                if let Some(p) = t.place.pitch() {
                    let under = w.roads.asphalt_at(p.pos, 0.0, |_| false);
                    println!("  asphalt under {:?} (own {}), same street {:?}", under.map(|s| s.0), p.segment.0, under.map(|s| w.same_street(p.segment, s)));
                    for k in 0..8 {
                        let q = p.queue_spot(k, t.kind.cart());
                        println!("  queue {k} ({:.1},{:.1}) asphalt {:?}", q.x, q.y, w.roads.asphalt_at(q, 0.0, |_| false).map(|s| s.0));
                    }
                }
            }
        }
        "placed" => {
            placed(&w, &args[3..]);
            // As after the hourly refresh of the racks.
            w.refresh_bike_racks();
            println!("after the racks' refresh:");
            placed(&w, &args[3..]);
        }
        "node" => {
            for a in &args[3..] {
                node(&w, nd_sim::roads::NodeId(a.parse().unwrap()));
            }
        }
        "water" => {
            let under = w.lots_under_water();
            println!("{}: {} built lots, {} under the water", args[2], w.lots.values().filter(|l| l.building.is_some()).count(), under.len());
            for id in under {
                let l = &w.lots[id];
                println!("  {id:?} {:?} at ({:.0},{:.0}) pad {:.2}", l.building.and_then(|b| w.buildings.get(b)).map(|b| &b.name), l.center.x, l.center.y, w.lot_pad(id));
            }
        }
        _ => eprintln!("bridges | turns | water"),
    }
}

/// Over the asphalt of any street at grade (whatever pavement of another
/// street also lies there: a stair stands on one thing or the other).
fn in_lanes(w: &World, p: Vec2) -> bool {
    w.roads.segments_near(p, 14.0).into_iter().any(|sid| {
        let s = w.roads.segment(sid);
        let (a, b) = w.roads.segment_points(sid);
        let (t, q) = nd_sim::geom::project_on_segment(p, a, b);
        s.is_street() && !s.tunnel && w.roads.segment_level(sid, t).abs() < 2.0 && q.distance(p) < s.half_width() - 0.3
    })
}

fn bridges(w: &World, at: &[String]) {
    let near = (at.len() >= 3).then(|| (Vec2::new(at[0].parse().unwrap(), at[1].parse().unwrap()), at[2].parse::<f32>().unwrap()));
    let (mut n, mut bad) = (0, 0);
    for f in &w.walk.footbridges {
        let c = &w.walk.crossings[f.crossing as usize];
        n += 1;
        let ends: Vec<String> = (0..2)
            .map(|i| {
                let foot = in_lanes(w, f.foot[i]);
                let top = in_lanes(w, f.top[i]);
                format!("{:?}{} top ({:.0},{:.0}){} foot ({:.0},{:.0}){}", f.stairs[i].kind, if f.joined[i] { " joined" } else { "" }, f.top[i].x, f.top[i].y, if top { " IN ROAD" } else { "" }, f.foot[i].x, f.foot[i].y, if foot { " IN ROAD" } else { "" })
            })
            .collect();
        let wrong = ends.iter().any(|e| e.contains("IN ROAD"));
        bad += wrong as usize;
        if near.map_or(wrong, |(p, r)| c.mid.distance(p) < r) {
            println!("  crossing {} {:?} at ({:.0},{:.0}) seg {} node {:?} ramp {} ring {} closed {}: {}", f.crossing, c.kind, c.mid.x, c.mid.y, c.segment.0, c.node.map(|n| n.0), c.ramp, c.ring, c.closed, ends.join(" | "));
        }
    }
    println!("{n} footbridges, {bad} with an end in the road");
}

fn turns(w: &World) {
    let net = &w.traffic.net;
    let (mut n, mut loops, mut sharp) = (0, 0, 0);
    for l in &net.lanes {
        let LaneKind::Connector { node, .. } = l.kind else { continue };
        if !l.permitted || l.uturn {
            continue;
        }
        n += 1;
        let pts = &l.points;
        let sweep: f32 = pts.windows(3).map(|p| (p[1] - p[0]).angle_to(p[2] - p[1])).filter(|a| a.is_finite()).sum::<f32>().to_degrees();
        let into_ring = w.roads.ring_of_node(node).is_some();
        if sweep.abs() > 180.0 {
            loops += 1;
            println!("  LOOP node {} at ({:.0},{:.0}) sweeps {sweep:.0} len {:.1} {:?}", node.0, pts[0].x, pts[0].y, l.length, pts.iter().map(|p| (p.x, p.y)).collect::<Vec<_>>());
            let n = w.roads.node(node);
            println!("    node pos ({:.1},{:.1}) radius {:.1} streets {:?}", n.pos.x, n.pos.y, net.node_radius[node.0 as usize], n.segments.iter().map(|s| (s.0, w.roads.segment(*s).alive, w.roads.segment(*s).ring)).collect::<Vec<_>>());
            for (tag, ids) in [("from", &l.prev), ("to", &l.next)] {
                for &id in ids.iter() {
                    let x = &net.lanes[id as usize];
                    println!("    {tag} L{id} {:?} len {:.1} start ({:.1},{:.1}) end ({:.1},{:.1}) dir_in {:?} dir_out {:?}", x.kind, x.length, x.start().x, x.start().y, x.end().x, x.end().y, (x.points[1]-x.points[0]).normalize_or_zero(), (x.end()-x.points[x.points.len()-2]).normalize_or_zero());
                    if let LaneKind::Road { segment, .. } = x.kind {
                        let s = w.roads.segment(segment);
                        let (a, b) = w.roads.segment_points(segment);
                        println!("      seg {} a {} ({:.1},{:.1}) b {} ({:.1},{:.1}) lanes {}+{} ring {} len {:.1}", segment.0, s.a.0, a.x, a.y, s.b.0, b.x, b.y, s.lanes_fwd, s.lanes_bwd, s.ring, a.distance(b));
                    }
                }
            }
        } else if into_ring && sweep.abs() > 120.0 {
            sharp += 1;
            println!("  SHARP ring node {} at ({:.0},{:.0}) sweeps {sweep:.0} len {:.1}", node.0, pts[0].x, pts[0].y, l.length);
        }
    }
    let mut worst = 0.0f32;
    let mut uneven = 0;
    for l in &net.lanes {
        let Some(r) = l.right else { continue };
        let r = &net.lanes[r as usize];
        let off = (r.start() - l.start()).dot((l.end() - l.start()).normalize_or_zero()).abs().max((r.length - l.length).abs());
        uneven += (off > 0.05) as usize;
        worst = worst.max(off);
    }
    println!("{uneven} pairs of lanes side by side not level, worst {worst:.1} m");
    println!("{n} permitted turns, {loops} loops, {sharp} sharp at a roundabout");
}

fn node(w: &World, id: nd_sim::roads::NodeId) {
    let net = &w.traffic.net;
    let n = w.roads.node(id);
    println!("node {} ({:.1},{:.1}) radius {:.1}", id.0, n.pos.x, n.pos.y, net.node_radius[id.0 as usize]);
    for &sid in &n.segments {
        let s = w.roads.segment(sid);
        if !s.alive {
            continue;
        }
        let (a, b) = w.roads.segment_points(sid);
        let d = (b - a).normalize_or_zero();
        println!("  seg {} {}->{} ({:.1},{:.1})->({:.1},{:.1}) len {:.1} lanes {}+{} ring {} ramp {} street {}", sid.0, s.a.0, s.b.0, a.x, a.y, b.x, b.y, a.distance(b), s.lanes_fwd, s.lanes_bwd, s.ring, s.ramp, s.is_street());
        for &l in net.lanes_on(&sid).into_iter().flatten() {
            let x = &net.lanes[l as usize];
            println!("    L{l} {:?} along {:.1}..{:.1} arrows {:03b}", x.kind, (x.start() - a).dot(d), (x.end() - a).dot(d), x.arrows);
        }
    }
    for (k, l) in net.lanes.iter().enumerate() {
        let nd_sim::traffic::LaneKind::Connector { node, approach } = l.kind else { continue };
        if node != id {
            continue;
        }
        let pts = &l.points;
        let sweep: f32 = pts.windows(3).map(|p| (p[1] - p[0]).angle_to(p[2] - p[1])).filter(|a| a.is_finite()).sum::<f32>().to_degrees();
        println!("  C{k} ap {approach} {:?}->{:?} turn {} sweep {sweep:.0} len {:.1} permitted {} uturn {}", l.prev, l.next, l.turn, l.length, l.permitted, l.uturn);
    }
}

fn placed(w: &World, at: &[String]) {
    let near = (at.len() >= 3).then(|| (Vec2::new(at[0].parse().unwrap(), at[1].parse().unwrap()), at[2].parse::<f32>().unwrap()));
    let found = w.placed_on_asphalt();
    let mut counts: std::collections::BTreeMap<&str, usize> = Default::default();
    for (what, p, s) in &found {
        *counts.entry(what).or_default() += 1;
        if near.is_some_and(|(c, r)| c.distance(*p) < r) {
            println!("  {what} at ({:.1},{:.1}) on street piece {}", p.x, p.y, s.0);
        }
    }
    println!("on asphalt: {} {:?}", found.len(), counts);
    let mut kinds: std::collections::BTreeMap<String, usize> = Default::default();
    for r in w.vehicles.bikes.racks.values() {
        let half = r.capacity as f32 * nd_sim::bike_parking::SLOT * 0.5;
        if [-1.0f32, 0.0, 1.0].iter().any(|k| w.roads.on_asphalt(r.pos + r.along * half * k)) {
            *kinds.entry(format!("{:?}", r.kind)).or_default() += 1;
        }
    }
    println!("racks on asphalt by kind {kinds:?} of {}", w.vehicles.bikes.racks.len());
}

fn testgeo() {
    use nd_sim::roads::RoadNetwork;
    let mut roads = RoadNetwork::default();
    let centre = Vec2::new(-838.5, 563.0);
    let on_ring = |deg: f32| centre + Vec2::from_angle(deg.to_radians()) * 62.6;
    let mut ring = vec![on_ring(76.0), on_ring(62.0)];
    ring.extend([(-797.7, 610.5), (-790.6, 603.3), (-784.7, 595.0), (-780.3, 585.9), (-777.3, 576.2), (-776.0, 566.2)].map(|(x, y)| Vec2::new(x, y)));
    ring.extend([on_ring(-6.0), on_ring(-15.0)]);
    roads.add_polyline(&ring, 2, 0);
    for s in roads.segments.iter_mut() {
        s.ring = true;
    }
    roads.rings.push(nd_sim::roads::Ring { center: centre, radius: 62.6, lanes: 2, level: 0.0 });
    let far = Vec2::new(-749.8, 563.0);
    roads.add_polyline(&[Vec2::new(-780.3, 585.9), Vec2::new(-772.6, 580.1), far], 2, 2);
    roads.add_polyline(&[Vec2::new(-731.7, 549.4), far], 2, 2);
    roads.add_polyline(&[Vec2::new(-756.8, 628.0), far], 1, 0);
    if std::env::args().nth(2).is_some() {
        roads = RoadNetwork::default();
        let at = Vec2::new(922.4, 498.7);
        let slip: Vec<Vec2> = [60.0f32, 45.0, 37.5, 29.7, 22.5, 15.1, 7.3, 0.0].iter().map(|&x| at + Vec2::new(x, 0.0)).collect();
        roads.add_polyline(&slip, 1, 0);
        roads.add_polyline(&[at + Vec2::new(-131.9, 2.0), at, at + Vec2::new(-57.2, 189.1)], 2, 2);
        roads.add_polyline(&[at, at + Vec2::new(94.4, -38.6)], 2, 2);
        for s in roads.segments.iter_mut().filter(|s| s.lanes_bwd == 0) {
            s.ramp = true;
        }
    }
    let mut t = nd_sim::traffic::Traffic::default();
    t.rebuild(&roads);
    for (k, l) in t.net.lanes.iter().enumerate() {
        let sweep: f32 = l.points.windows(3).map(|p| (p[1] - p[0]).angle_to(p[2] - p[1])).filter(|a| a.is_finite()).sum::<f32>().to_degrees();
        println!("L{k} {:?} {:?}..{:?} len {:.1} sweep {sweep:.0} prev {:?} next {:?}", l.kind, l.start(), l.end(), l.length, l.prev, l.next);
    }
}
