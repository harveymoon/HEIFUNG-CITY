//! [r30-junctions] (PT31-31) Every junction node near a point of a saved
//! city: its streets (tunnel, level, lanes), the approaches with their
//! arrows and paths, each incoming lane's connectors (turn, permitted) and
//! the player's lane rules and junction rules there; then the vehicles near
//! the point with their routes ahead.
//! `cargo run --profile fast -p nd_sim --features probes --example r30_junction_probe -- <save.ron> <x> <y> [radius]`
//! With only the save: the cars on the road after the load, and what the
//! load did with them (taken off, carried by migration 14).

use nd_sim::traffic::LaneKind;
use nd_sim::{Vec2, World};

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let w = World::read_save(&args[1]).expect("load");
    let rep = w.load_report.as_ref();
    println!(
        "{}: cars on the road {} (dropped on load {}, carried kept/rerouted/lost {:?}), swallowed pieces {}, from version {:?}",
        args[1],
        w.traffic.cars.len(),
        rep.map_or(0, |r| r.cars_dropped),
        rep.and_then(|r| r.cars_carried),
        w.traffic.net.swallowed.len(),
        rep.map(|r| r.from_version)
    );
    if args.len() < 4 {
        return;
    }
    let p = Vec2::new(args[2].parse().unwrap(), args[3].parse().unwrap());
    let r: f32 = args.get(4).and_then(|s| s.parse().ok()).unwrap_or(60.0);
    let net = &w.traffic.net;
    let name = |l: u32| -> String {
        match net.lanes.get(l as usize).map(|x| &x.kind) {
            Some(LaneKind::Road { segment, forward, index }) => format!("L{l}=s{}{}{}", segment.0, if *forward { "+" } else { "-" }, index),
            Some(LaneKind::Connector { node, .. }) => {
                let x = &net.lanes[l as usize];
                format!("L{l}=c@n{} t{}{}{}", node.0, x.turn, if x.permitted { "" } else { "(x)" }, if x.uturn { "U" } else { "" })
            }
            None => format!("L{l}=?"),
        }
    };
    for (i, n) in w.roads.nodes.iter().enumerate() {
        if n.pos.distance(p) > r {
            continue;
        }
        let nid = nd_sim::NodeId(i as u32);
        let segs: Vec<nd_sim::SegmentId> = w.roads.streets_at(nid).collect();
        if segs.is_empty() {
            continue;
        }
        println!("node {} at ({:.1},{:.1}) z {:.2}", i, n.pos.x, n.pos.y, w.road_z.get(i).copied().unwrap_or(f32::NAN));
        for s in &segs {
            let seg = w.roads.segment(*s);
            let other = if seg.a == nid { seg.b } else { seg.a };
            let dir = (w.roads.node(other).pos - n.pos).normalize_or_zero();
            println!("  seg {} {}->{} dir ({:.2},{:.2}) lanes {}+{} tunnel {} viaduct {} bridge {} kind {:?} len {:.0}", s.0, seg.a.0, seg.b.0, dir.x, dir.y, seg.lanes_fwd, seg.lanes_bwd, seg.tunnel, seg.viaduct, seg.bridge, seg.kind, w.roads.node(seg.a).pos.distance(w.roads.node(seg.b).pos));
        }
        for (ai, ap) in net.approaches.iter().enumerate() {
            if ap.node != nid {
                continue;
            }
            println!("  approach {ai} from seg {} exits {:03b} arrows {:?} fixed {} paths {:?}", ap.segment.0, ap.exits, ap.arrows.iter().map(|a| format!("{a:03b}")).collect::<Vec<_>>(), ap.fixed, ap.paths);
            for &l in &ap.lanes {
                let lane = &net.lanes[l as usize];
                let outs: Vec<String> = lane.next.iter().map(|&c| format!("{} -> {}", name(c), net.lanes[c as usize].next.iter().map(|&o| name(o)).collect::<Vec<_>>().join(","))).collect();
                println!("    {} arrows {:03b}: {}", name(l), lane.arrows, outs.join(" | "));
                for &c in &lane.next {
                    let cl = &net.lanes[c as usize];
                    // How far the connector turns along its length (a loop turns past 270 degrees).
                    let mut sweep = 0.0f32;
                    for k in 1..cl.points.len().saturating_sub(1) {
                        let (d0, d1) = (cl.points[k] - cl.points[k - 1], cl.points[k + 1] - cl.points[k]);
                        sweep += d0.perp_dot(d1).atan2(d0.dot(d1));
                    }
                    let pts: Vec<String> = cl.points.iter().map(|p| format!("({:.1},{:.1})", p.x, p.y)).collect();
                    println!("      {} len {:.1} sweep {:.0} deg pts {}", name(c), cl.length, sweep.to_degrees(), pts.join(" "));
                }
            }
        }
        for rule in &w.traffic.lane_use {
            if rule.node == nid || rule.at.is_some_and(|a| a.distance(n.pos) < 5.0) {
                println!("  LANE RULE {:?}", rule);
            }
        }
        for rule in &w.traffic.junction_rules {
            if rule.at.distance(n.pos) < 5.0 {
                println!("  JUNCTION RULE {:?}", rule);
            }
        }
    }
    println!("lane rules in the city: {}", w.traffic.lane_use.len());
    for (id, c) in w.traffic.cars.iter() {
        if c.pos.distance(p) > r * 0.6 {
            continue;
        }
        let ahead: Vec<String> = c.route.iter().skip(c.idx).take(14).map(|&l| name(l)).collect();
        println!("car {:?} at ({:.1},{:.1}) idx {} : {}", id, c.pos.x, c.pos.y, c.idx, ahead.join(" "));
        if std::env::var("CAR").is_ok_and(|v| format!("{id:?}").contains(&v)) {
            // The whole route: each junction passed, where and which way.
            let mut prev = c.pos;
            let mut total = 0.0;
            for &l in &c.route {
                let lane = &net.lanes[l as usize];
                total += lane.length;
                if let LaneKind::Connector { node, .. } = lane.kind {
                    let at = w.roads.node(node).pos;
                    if lane.turn != 0 || at.distance(prev) > 150.0 {
                        println!("   n{} ({:.0},{:.0}) z {:.1} turn {} at {:.0} m", node.0, at.x, at.y, w.road_z[node.0 as usize], lane.turn, total);
                        prev = at;
                    }
                }
            }
            println!("   route {:.0} m, ends at {:?}", total, c.route.last().map(|&l| net.lanes[l as usize].points.last().copied()));
        }
    }
}
