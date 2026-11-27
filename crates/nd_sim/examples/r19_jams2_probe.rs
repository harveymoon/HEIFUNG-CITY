//! [r19-jams2] Knot probe: the long-standing heads of jams in detail. Loads
//! a save, runs it with the soak probe's mind (HybridMind + MockBackend, so
//! the run matches `r19_soak_probe` tick for tick), and at each hour given
//! dumps every head of a jam standing longer than `ND_MIN_STALL` traffic
//! seconds (default 480, two game hours): its wait, the next lanes of its
//! route, the junction it waits to enter and every car in that junction's
//! box, the crossings on its way and its re-plan state.
//!
//! PERTURB=k: the first k ticks with the idle mind (as `r19_soak_probe`).
//!
//! cargo run --profile fast -p nd_sim --example r19_jams2_probe -- save.ron 6 12 24
use nd_sim::traffic::{CarId, LaneKind};
use nd_sim::World;
use std::collections::BTreeMap;

fn lane_text(w: &World, l: u32) -> String {
    let t = &w.traffic;
    let lane = &t.net.lanes[l as usize];
    let ring = |n: &nd_sim::roads::NodeId| t.net.rings.nodes.get(n).map(|r| r.ring as i64).unwrap_or(-1);
    match lane.kind {
        LaneKind::Road { segment, forward, .. } => {
            let s = w.roads.segment(segment);
            format!("L{l} seg {} {:?} fwd {forward} len {:.0} cars {} next {:?}", segment.0, s.kind, lane.length, lane.cars.len(), lane.next)
        }
        LaneKind::Connector { node, approach } => format!("L{l} junction {} ap {approach} ring {} turn {} green {} len {:.0} cars {} next {:?}", node.0, ring(&node), lane.turn, lane.green, lane.length, lane.cars.len(), lane.next),
    }
}

fn car_line(w: &World, id: CarId) -> String {
    let t = &w.traffic;
    let c = &t.cars[id];
    let lane = c.route.get(c.idx).copied().unwrap_or(u32::MAX);
    format!(
        "{:?} ({:.0},{:.0}) v {:.1} {:?} {} stalled {:.0} s {:.1} L{lane} idx {}/{} entering {} replans {} cooldown {:.0} age {:.0} avoided {:?} errand {:?}",
        id,
        c.pos.x,
        c.pos.y,
        c.v,
        c.wait,
        t.stop_reason(id).key(),
        c.stalled,
        c.s,
        c.idx,
        c.route.len(),
        c.entering,
        c.replans,
        c.cooldown,
        c.age,
        c.avoided,
        c.errand
    )
}

fn dump(w: &World, min_stall: f32) {
    let t = &w.traffic;
    let mut heads: BTreeMap<CarId, usize> = BTreeMap::new();
    for (id, c) in t.cars.iter() {
        if c.v >= 0.5 || c.stalled < min_stall {
            continue;
        }
        if let Some(h) = t.jam_chain(id).head() {
            *heads.entry(h).or_default() += 1;
        }
    }
    let mut rows: Vec<_> = heads.into_iter().collect();
    rows.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
    println!("-- day {} {} : {} heads of cars stalled >= {min_stall:.0}", w.clock.day() + 1, w.clock.format_hhmm(), rows.len());
    for (h, n) in rows.iter().take(12) {
        let c = &t.cars[*h];
        let ch = t.jam_chain(*h);
        println!("HEAD {n} behind: {} cycle {}", car_line(w, *h), ch.cycle);
        if std::env::var("ND_NEAR").is_ok() {
            let mut near: Vec<_> = t.cars.iter().filter(|(o, x)| *o != *h && x.pos.distance(c.pos) < 35.0).collect();
            near.sort_by(|a, b| a.1.pos.distance(c.pos).total_cmp(&b.1.pos.distance(c.pos)));
            for (o, x) in near {
                let by = t.stop_reason(o).by().map(|b| format!(" by {b:?}")).unwrap_or_default();
                println!("   near {}{by} | {}", car_line(w, o), lane_text(w, x.route[x.idx]));
            }
        }
        if let Some(b) = t.stop_reason(*h).by() {
            println!("   by: {}", car_line(w, b));
        }
        for k in c.idx..(c.idx + 4).min(c.route.len()) {
            let l = c.route[k];
            let holds = t.peds.holds.get(&l).map(|v| v.len()).unwrap_or(0);
            let watch = t.peds.watch.get(&l).map(|v| v.iter().map(|x| format!("{:.0}", x.s)).collect::<Vec<_>>().join(",")).unwrap_or_default();
            println!("   route[{k}] {} | holds {holds} watch [{watch}]", lane_text(w, l));
            let lane = &t.net.lanes[l as usize];
            if let LaneKind::Connector { node, .. } = lane.kind {
                if let Some(inter) = t.net.node_intersection.get(node.0 as usize).and_then(|&i| t.net.intersections.get(i)) {
                    println!("     junction {}: approaches {} signalized {} ruled {}", node.0, inter.approaches, inter.signalized, inter.ruled);
                    for &(cl, ap) in &inter.connectors {
                        for &o in &t.net.lanes[cl as usize].cars {
                            println!("       box ap {ap} L{cl}: {}", car_line(w, o));
                        }
                    }
                }
                // The lanes of the exit after it and their tails.
                if let Some(&ex) = c.route.get(k + 1) {
                    let el = &t.net.lanes[ex as usize];
                    let tail = el.cars.first().map(|&o| format!("tail s {:.1} v {:.1} {}", t.cars[o].s, t.cars[o].v, t.stop_reason(o).key())).unwrap_or_default();
                    println!("     exit L{ex} len {:.0} cars {} {tail}", el.length, el.cars.len());
                }
                break;
            }
        }
    }
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let mut w = World::read_save(&args[1]).expect("load");
    let hours: Vec<u64> = args[2..].iter().filter_map(|s| s.parse().ok()).collect();
    let min_stall: f32 = std::env::var("ND_MIN_STALL").ok().and_then(|s| s.parse().ok()).unwrap_or(480.0);
    let mut minds = nd_minds::HybridMind::new(Box::new(nd_minds::MockBackend::default()));
    let perturb: u64 = std::env::var("PERTURB").ok().and_then(|s| s.parse().ok()).unwrap_or(0);
    for _ in 0..perturb {
        w.tick(&mut nd_sim::mind::IdleMind);
        w.drain_events();
    }
    if std::env::var("ND_RINGS").is_ok() {
        let mut by: BTreeMap<usize, Vec<String>> = BTreeMap::new();
        for (n, r) in &w.traffic.net.rings.nodes {
            by.entry(r.ring).or_default().push(format!("{}(e{} x{} t{})", n.0, r.entries.len(), r.exits.len(), r.through.len()));
        }
        for (k, v) in &by {
            let mut v = v.clone();
            v.sort();
            println!("ring {k}: {}", v.join(" "));
        }
    }
    let start = w.clock.tick;
    println!("loaded: day {} {} vehicles {}", w.clock.day() + 1, w.clock.format_hhmm(), w.traffic.cars.len());
    for h in hours {
        while w.clock.tick < start + h * 60 {
            w.tick(&mut minds);
            w.drain_events();
        }
        dump(&w, min_stall);
    }
}
