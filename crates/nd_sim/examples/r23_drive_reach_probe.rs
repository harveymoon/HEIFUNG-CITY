//! [r23-fix] Why a car on a road joined to the destination's finds no lane
//! route: for given (from segment, to segment) pairs, the routes found
//! plain and into pockets, and whether the lanes are trap lanes. Not part
//! of the game.
//!
//! cargo run --profile fast -p nd_sim --example r23_drive_reach_probe -- <save.ron> <from_seg>:<to_seg> ...
use nd_sim::{SegmentId, World};

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let w = World::read_save(&args[1]).expect("load");
    let net = &w.traffic.net;
    let traps = net.trap.iter().filter(|t| **t).count();
    println!("lanes {} trap lanes {}", net.lanes.len(), traps);
    if let Some(spec) = args.iter().find(|a| a.starts_with("segs=")) {
        for t in spec[5..].split(',') {
            let sid = SegmentId(t.parse().unwrap());
            let x = w.roads.try_segment(sid).unwrap();
            println!("seg {} a {} {:?} (lvl {:.1}) -> b {} {:?} (lvl {:.1}) fwd/bwd {}/{} via {} br {} hw {}", sid.0, x.a.0, w.roads.node(x.a).pos, w.roads.node(x.a).level, x.b.0, w.roads.node(x.b).pos, w.roads.node(x.b).level, x.lanes_fwd, x.lanes_bwd, x.viaduct, x.bridge, x.is_highway());
            for &l in net.segment_lanes.get(&sid).map(|v| v.as_slice()).unwrap_or(&[]) {
                let lane = &net.lanes[l as usize];
                let nx: Vec<String> = lane.next.iter().map(|n| { let c = &net.lanes[*n as usize]; format!("{}{}->{:?}", n, if c.permitted { "" } else { "X" }, c.next) }).collect();
                println!("   lane {l} end_node {} arrows {:#b} next [{}] prev {:?}", lane.end_node.0, lane.arrows, nx.join(" "), lane.prev);
            }
        }
        return;
    }
    // Forward reach over lanes from the first segment's first lane, backward from the second's.
    if let Some(spec) = args.iter().find(|a| a.starts_with("reach=")) {
        let (a, b) = spec[6..].split_once(':').unwrap();
        let la = net.segment_lanes[&SegmentId(a.parse().unwrap())][0];
        let lb = net.segment_lanes[&SegmentId(b.parse().unwrap())][0];
        let bfs = |start: u32, fwd: bool| -> Vec<bool> {
            let mut seen = vec![false; net.lanes.len()];
            let mut q = vec![start];
            seen[start as usize] = true;
            while let Some(l) = q.pop() {
                let lane = &net.lanes[l as usize];
                let mut nb: Vec<u32> = if fwd { lane.next.iter().copied().filter(|n| net.lanes[*n as usize].permitted).collect() } else { lane.prev.iter().copied().filter(|_| lane.permitted).collect() };
                nb.extend(lane.left);
                nb.extend(lane.right);
                for n in nb {
                    if !seen[n as usize] {
                        seen[n as usize] = true;
                        q.push(n);
                    }
                }
            }
            seen
        };
        for (name, set) in [("forward from", bfs(la, true)), ("backward to", bfs(lb, false))] {
            let reached = |s: SegmentId| net.segment_lanes.get(&s).is_some_and(|ls| ls.iter().any(|l| set[*l as usize]));
            println!("{name}: {} lanes", set.iter().filter(|x| **x).count());
            for (i, n) in w.roads.nodes.iter().enumerate() {
                let st: Vec<SegmentId> = n.segments.iter().copied().filter(|s| w.roads.try_segment(*s).is_some_and(|x| x.alive && x.kind == nd_sim::roads::RoadKind::Street)).collect();
                let (r, u): (Vec<SegmentId>, Vec<SegmentId>) = st.iter().partition(|s| reached(**s));
                if !r.is_empty() && !u.is_empty() {
                    let d = |ss: &[SegmentId]| ss.iter().map(|s| { let x = w.roads.try_segment(*s).unwrap(); format!("{}({}/{}{}{}{})", s.0, x.lanes_fwd, x.lanes_bwd, if x.viaduct { " via" } else { "" }, if x.bridge { " br" } else { "" }, if x.ring { " ring" } else { "" }) }).collect::<Vec<_>>().join(" ");
                    println!("  node {i} at {:?} level {:.1}: reached [{}] not [{}]", n.pos, n.level, d(&r), d(&u));
                }
            }
        }
        return;
    }
    for pair in &args[2..] {
        let (a, b) = pair.split_once(':').unwrap();
        let (a, b): (u32, u32) = (a.parse().unwrap(), b.parse().unwrap());
        let sa = SegmentId(a);
        let sb = SegmentId(b);
        let pa = w.roads.try_segment(sa).map(|s| (w.roads.node(s.a).pos + w.roads.node(s.b).pos) * 0.5);
        let pb = w.roads.try_segment(sb).map(|s| (w.roads.node(s.a).pos + w.roads.node(s.b).pos) * 0.5);
        let (Some(pa), Some(pb)) = (pa, pb) else { println!("{pair}: no segment"); continue };
        let la = net.segment_lanes.get(&sa).cloned().unwrap_or_default();
        let lb = net.segment_lanes.get(&sb).cloned().unwrap_or_default();
        let desc = |ls: &[u32]| ls.iter().map(|l| format!("{}{}{}", l, if net.trap.get(*l as usize).copied().unwrap_or(false) { "T" } else { "" }, if net.lanes[*l as usize].permitted { "" } else { "X" })).collect::<Vec<_>>().join(",");
        let sega = w.roads.try_segment(sa).unwrap();
        let segb = w.roads.try_segment(sb).unwrap();
        println!("{pair}: from {:?} lanes [{}] fwd/bwd {}/{} kind {:?} | to {:?} lanes [{}] fwd/bwd {}/{} kind {:?}", pa, desc(&la), sega.lanes_fwd, sega.lanes_bwd, sega.kind, pb, desc(&lb), segb.lanes_fwd, segb.lanes_bwd, segb.kind);
        let plain = net.find_route(sa, pa, sb, pb).map(|r| r.0.len());
        let pocket = net.find_route_into_pocket(sa, pa, sb, pb).map(|r| r.0.len());
        let any = la.iter().any(|&s| lb.iter().any(|&g| net.route_lanes(s, 0.0, g, net.lanes[g as usize].length * 0.5).is_some()));
        println!("   plain {plain:?} into pocket {pocket:?} any lane pair {any}");
        // How far the forward search from the start reaches, and backward to the goal.
        for (name, ls) in [("from", &la), ("to", &lb)] {
            for &l in ls.iter() {
                let lane = &net.lanes[l as usize];
                println!("   {name} lane {l}: next {:?} len {:.0}", lane.next, lane.length);
            }
        }
    }
}
