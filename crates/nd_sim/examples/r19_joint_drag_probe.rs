//! [r19-qa] Probe for "Edit tool junction drag breaks some junctions":
//! load a save and, for a sample of its junctions, drag each one `DIST`
//! metres with the Edit tool's joint (as `tool {edit_drag}` does) on a copy
//! of the city, implement, and check the junction is still one junction
//! with as many legs where it was dropped (not split into dead ends).
//!
//! cargo run --profile fast -p nd_sim --example r19_joint_drag_probe -- save.ron [count] [dist]

use nd_sim::{NodeId, Vec2, World};

fn live_degree(w: &World, n: NodeId) -> usize {
    w.roads.node(n).segments.iter().filter(|&&s| w.roads.try_segment(s).is_some()).count()
}

fn dead_ends_near(w: &World, at: Vec2, r: f32) -> usize {
    (0..w.roads.nodes.len()).map(|i| NodeId(i as u32)).filter(|&n| live_degree(w, n) == 1 && w.roads.node(n).pos.distance(at) < r).count()
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let src = args.get(1).cloned().expect("save path");
    let count: usize = args.get(2).and_then(|s| s.parse().ok()).unwrap_or(30);
    let dist: f32 = args.get(3).and_then(|s| s.parse().ok()).unwrap_or(8.0);
    let base = World::read_save(&src).expect("load");
    let only: Option<Vec2> = std::env::var("AT").ok().and_then(|s| {
        let v: Vec<f32> = s.split(',').filter_map(|x| x.trim().parse().ok()).collect();
        (v.len() == 2).then(|| Vec2::new(v[0], v[1]))
    });
    let plan = base.effective_plan().clone();
    let mut nodes: Vec<NodeId> = (0..base.roads.nodes.len())
        .map(|i| NodeId(i as u32))
        .filter(|&n| live_degree(&base, n) >= 3 && base.roads.ring_of_node(n).is_none() && base.roads.node(n).level.abs() < 0.5)
        .collect();
    if let Some(at) = only {
        nodes.retain(|&n| base.roads.node(n).pos.distance(at) < 6.0);
    }
    let step = (nodes.len() / count.max(1)).max(1);
    println!("{} junctions with 3+ legs; trying every {step}th", nodes.len());
    let (mut ok, mut refused, mut broken, mut skipped) = (0, 0, 0, 0);
    for &n in nodes.iter().step_by(step).take(count) {
        let node = base.roads.node(n);
        let at = node.pos;
        let legs = live_degree(&base, n);
        let kinds: Vec<String> = node.segments.iter().filter_map(|&s| base.roads.try_segment(s)).map(|s| format!("{:?}{}{}", s.kind, if s.ramp { "/ramp" } else { "" }, if s.ring { "/ring" } else { "" })).collect();
        let near: Vec<String> = plan.gestures.iter().filter_map(|(id, g)| {
            let pts = g.points();
            let d = pts.iter().map(|p| p.distance(at)).fold(f32::MAX, f32::min);
            (d < 15.0).then(|| format!("g{}:{:.1}m/{}pts", id.0, d, pts.len()))
        }).collect();
        if only.is_some() {
            for (id, g) in &plan.gestures {
                if !matches!(g, nd_sim::Gesture::Road { .. }) { continue; }
                let line = g.road_polyline();
                let d = nd_sim::geom::distance_to_polyline(at, &line);
                if d < 20.0 {
                    let pts: Vec<String> = g.points().iter().map(|p| format!("({:.1},{:.1})", p.x, p.y)).collect();
                    println!("      g{} line {:.2} m off; {:?} {:?}", id.0, d, pts, g);
                    for &sid in &node.segments {
                        if let Some(sg) = base.roads.try_segment(sid) {
                            let o = if sg.a == n { sg.b } else { sg.a };
                            let mid = (at + base.roads.node(o).pos) * 0.5;
                            println!("        mid of seg {} is {:.2} m off its line", sid.0, nd_sim::geom::distance_to_polyline(mid, &line));
                        }
                    }
                }
            }
        }
        if only.is_some() {
            println!("      joint_of_node: {:?}", base.joint_of_node(&plan, n));
            for &sid in &node.segments {
                if let Some(sg) = base.roads.try_segment(sid) {
                    let o = if sg.a == n { sg.b } else { sg.a };
                    let op = base.roads.node(o).pos;
                    println!("      seg {} to node {} ({:.1},{:.1}) mid ({:.1},{:.1})", sid.0, o.0, op.x, op.y, (at.x + op.x) * 0.5, (at.y + op.y) * 0.5);
                }
            }
        }
        println!("    node {} kinds {:?} level {:.1} gestures with a point within 15 m {:?}", n.0, kinds, node.level, near);
        let Some(j) = base.joint_at(&plan, at, 8.0) else {
            skipped += 1;
            println!("  node {} ({:.0},{:.0}) {legs} legs: no joint to grab", n.0, at.x, at.y);
            continue;
        };
        if !j.is_junction() {
            skipped += 1;
            println!("  node {} ({:.0},{:.0}) {legs} legs: grabbed a lone point (points {:?} through {:?})", n.0, at.x, at.y, j.points, j.through);
            continue;
        }
        // Drag away from the legs' mean direction (into open-ish space): along the bisector of the widest gap is fancier; a fixed diagonal is enough.
        let to = j.at + Vec2::new(dist * 0.6, dist * 0.8);
        let mut w = base.exact_copy();
        let dead_before = dead_ends_near(&w, at, 80.0);
        w.set_gestures(w.hold(&j).moved(to), true);
        match w.try_implement() {
            Err(e) => {
                refused += 1;
                println!("  node {} ({:.0},{:.0}) {legs} legs, {} roads: REFUSED: {e}", n.0, at.x, at.y, j.gestures().len());
            }
            Ok(()) => {
                let got = w.roads.node_near(to, 2.5).map(|m| live_degree(&w, m)).unwrap_or(0);
                let dead_after = dead_ends_near(&w, at, 80.0);
                if got != legs || dead_after > dead_before {
                    broken += 1;
                    println!(
                        "  node {} ({:.0},{:.0}) {legs} legs: BROKEN: {got} legs at the new spot, dead ends near {dead_before} -> {dead_after}; joint points {:?} through {:?}",
                        n.0, at.x, at.y, j.points, j.through
                    );
                } else {
                    ok += 1;
                }
            }
        }
    }
    println!("ok {ok} refused {refused} broken {broken} skipped {skipped}");
}
