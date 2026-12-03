//! [r26-lanepaths] The junctions near a point of a saved city: their
//! streets (highway, slip road, lanes, one way) and which lanes of each
//! arriving street reach which street; then (with `minutes`) the city run
//! that long, counting vehicles standing still on highway lanes within
//! 400 m of the point.
//! `cargo run --profile fast -p nd_sim --example lanepaths_probe -- <save.ron> <x> <y> [minutes]`

use nd_minds::RuleBasedMind;
use nd_sim::traffic::LaneKind;
use nd_sim::{Vec2, World};

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let p = Vec2::new(args[2].parse().unwrap(), args[3].parse().unwrap());
    let minutes: u64 = args.get(4).and_then(|s| s.parse().ok()).unwrap_or(0);
    // ND_OLD_FAN=1: the junction fan from before r26 at diverges and merges.
    if std::env::var("ND_OLD_FAN").is_ok_and(|v| v == "1") {
        nd_sim::traffic::FLOW_PLANS.store(false, std::sync::atomic::Ordering::Relaxed);
    }
    let mut w = World::from_save_bytes(&std::fs::read(&args[1]).unwrap()).expect("load");
    let net = &w.traffic.net;
    for inter in &net.intersections {
        let at = w.roads.node(inter.node).pos;
        if at.distance(p) > 250.0 || inter.approaches < 3 {
            continue;
        }
        println!("junction node {} at ({:.0},{:.0}) approaches {}", inter.node.0, at.x, at.y, inter.approaches);
        for s in w.roads.streets_at(inter.node) {
            let seg = w.roads.segment(s);
            println!("  street {} lanes {}+{} highway {} ramp {} name {:?}", s.0, seg.lanes_fwd, seg.lanes_bwd, seg.is_highway(), seg.ramp, w.streets.of(s).map(|x| x.name.clone()));
        }
        for &(l, _) in &inter.incoming {
            let lane = &net.lanes[l as usize];
            let LaneKind::Road { segment, index, .. } = lane.kind else { continue };
            let mut to: Vec<String> = lane.next.iter().filter_map(|&c| net.lanes[c as usize].next.first().map(|&o| (o, net.lanes[c as usize].permitted))).filter_map(|(o, ok)| match net.lanes[o as usize].kind {
                LaneKind::Road { segment, index, .. } => Some(format!("{}.{}{}", segment.0, index, if ok { "" } else { "(x)" })),
                _ => None,
            }).collect();
            to.sort();
            println!("    in {}.{} -> {}", segment.0, index, to.join(" "));
        }
    }
    if minutes == 0 {
        return;
    }
    let mut m = RuleBasedMind::default();
    let (mut stood, mut long, mut samples) = (0u64, 0u64, 0u64);
    let (mut hw, mut hw_stalled) = (0u64, 0u64);
    let mut finished = 0u64;
    // (Review of r26) What the vehicles leaving the road were: driven in at
    // a lot's gate, or lifted out by the city's airlift.
    let (mut drove_in, mut airlifts) = (0u64, 0u64);
    let mut heads: std::collections::BTreeMap<String, u64> = Default::default();
    let t0 = std::time::Instant::now();
    for k in 0..minutes {
        w.tick(&mut m);
        finished += w.traffic.gone.len() as u64;
        drove_in += w.traffic.gone.iter().filter(|g| g.drove_in).count() as u64;
        for e in w.drain_events() {
            if let nd_sim::SimEvent::Airlift { .. } = e {
                airlifts += 1;
            }
        }
        if k % 120 == 119 {
            println!("  {} near standing {stood} stalled {long}; highways stalled {hw_stalled}", w.clock.format_hhmm());
        }
        if k % 5 == 0 {
            for (id, c) in w.traffic.cars.iter() {
                let l = &w.traffic.net.lanes[c.route[c.idx] as usize];
                if (l.highway || l.ramp) && c.pos.distance(p) < 400.0 {
                    samples += 1;
                    stood += (c.v < 0.5) as u64;
                    long += (c.stalled > 60.0) as u64;
                }
                if (l.highway || l.ramp || l.is_connector()) && c.pos.distance(p) < 400.0 && c.stalled > 60.0 {
                    let r = w.traffic.stop_reason(id);
                    if !matches!(r, nd_sim::traffic::StopReason::Queued { .. }) {
                        let lane = match l.kind {
                            LaneKind::Road { segment, index, .. } => format!("{}.{}", segment.0, index),
                            _ => format!("conn->{:?}", l.next.first().map(|&o| match w.traffic.net.lanes[o as usize].kind { LaneKind::Road { segment, index, .. } => format!("{}.{}", segment.0, index), _ => String::new() })),
                        };
                        *heads.entry(format!("{} on {lane} next {:?}", r.key(), c.route.get(c.idx + 1).map(|&n| match w.traffic.net.lanes[n as usize].kind { LaneKind::Road { segment, index, .. } => format!("{}.{}", segment.0, index), _ => "conn".into() }))).or_insert(0u64) += 1;
                    }
                }
                if l.highway {
                    hw += 1;
                    hw_stalled += (c.stalled > 60.0) as u64;
                }
            }
        }
    }
    println!(
        "{minutes} min: near the point, highway vehicle samples {samples}, standing {stood}, stalled over a minute {long}; all highways: samples {hw}, stalled over a minute {hw_stalled}; vehicles off the road (arrived) {finished}; population {} treasury {:.0}; {:.1} ms a tick",
        w.citizens.len(),
        w.economy.treasury,
        t0.elapsed().as_secs_f64() * 1000.0 / minutes as f64
    );
    // (Review of r26) Turns missed at the solid line (a new way found
    // rather than stop for a gap) and the metres they added; vehicles
    // still on the road at the end (a long detour keeps them out there).
    let mt = &w.traffic.missed_turns;
    println!(
        "missed turns {} (+{:.0} m in all, {:.0} m each); on highways {} (+{:.0} m, {:.0} m each); buses {}; vehicles on the road at the end {}; of those off the road: drove in at a gate {drove_in}; airlift events {airlifts}",
        mt.count,
        mt.extra_m,
        mt.extra_m / mt.count.max(1) as f64,
        mt.highway,
        mt.highway_extra_m,
        mt.highway_extra_m / mt.highway.max(1) as f64,
        mt.buses,
        w.traffic.cars.len()
    );
    let mut h: Vec<_> = heads.into_iter().collect();
    h.sort_by(|a, b| b.1.cmp(&a.1));
    for (k, n) in h.into_iter().take(15) {
        println!("  head of a stall {n}: {k}");
    }
}

