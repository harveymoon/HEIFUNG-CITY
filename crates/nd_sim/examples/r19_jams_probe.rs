//! [r19-jams] Jam probe: why do vehicles stand on a save? Loads a save,
//! classifies every vehicle standing at load (after one tick, so the step
//! has recorded who waits for whom) and, after `hours`, every vehicle that
//! has not moved for 2 h: its own stop reason, the head of its jam
//! (`Traffic::jam_chain`) and what that head waits for. The biggest jams are
//! listed head by head.
//!
//! PERTURB=k: the first k ticks with the idle mind (as `r19_qa_probe`).
//!
//! cargo run --profile fast -p nd_sim --example r19_jams_probe -- save.ron [hours]

use nd_sim::traffic::{CarId, LaneKind};
use nd_sim::World;
use std::collections::{BTreeMap, HashMap};

fn kind(w: &World, id: CarId) -> &'static str {
    let c = &w.traffic.cars[id];
    if c.bus.is_some() {
        "bus"
    } else if c.cargo.is_some() {
        "lorry"
    } else if c.owned.is_some() {
        "car"
    } else if slotmap::Key::is_null(&c.citizen) {
        "city"
    } else {
        "cab/other"
    }
}

fn lane_text(w: &World, id: CarId) -> String {
    let c = &w.traffic.cars[id];
    let Some(&l) = c.route.get(c.idx) else { return "no lane".into() };
    let lane = &w.traffic.net.lanes[l as usize];
    match lane.kind {
        LaneKind::Road { segment, .. } => {
            let s = w.roads.segment(segment);
            format!("seg {} {:?} len {:.0} cars {} s {:.0}", segment.0, s.kind, lane.length, lane.cars.len(), c.s)
        }
        LaneKind::Connector { node, .. } => format!("junction {} cars {}", node.0, lane.cars.len()),
    }
}

/// Classify the standing vehicles in `ids`: own reasons, heads, biggest jams.
fn classify(w: &World, ids: &[CarId], label: &str, top: usize) {
    let t = &w.traffic;
    let mut own: BTreeMap<&str, usize> = BTreeMap::new();
    let mut heads: HashMap<CarId, (usize, bool)> = HashMap::new();
    for &id in ids {
        *own.entry(t.stop_reason(id).key()).or_default() += 1;
        let ch = t.jam_chain(id);
        if let Some(h) = ch.head() {
            let e = heads.entry(h).or_insert((0, ch.cycle));
            e.0 += 1;
            e.1 |= ch.cycle;
        }
    }
    println!("== {label}: {} vehicles", ids.len());
    println!("  own reasons: {own:?}");
    let mut by_head: BTreeMap<String, (usize, usize)> = BTreeMap::new();
    for (&h, &(n, cyc)) in &heads {
        let r = t.stop_reason(h);
        let key = if cyc { format!("cycle({})", r.key()) } else { r.key().to_string() };
        let e = by_head.entry(key).or_default();
        e.0 += 1;
        e.1 += n;
    }
    println!("  heads by reason (heads, vehicles behind incl.): {by_head:?}");
    let mut kerb: Vec<CarId> = ids.iter().copied().filter(|&id| matches!(t.stop_reason(id), nd_sim::traffic::StopReason::AtKerb { .. })).collect();
    kerb.sort_by(|a, b| t.cars[*b].stalled.total_cmp(&t.cars[*a].stalled).then(a.cmp(b)));
    for &k in kerb.iter().take(6) {
        let c = &t.cars[k];
        let l = c.route[c.idx];
        let lane = &t.net.lanes[l as usize];
        let near: Vec<String> = lane.cars.iter().filter(|&&o| (t.cars[o].s - c.s).abs() < 20.0).map(|&o| format!("{:.1}/{:.1}m v{:.1} {}", t.cars[o].s, t.cars[o].length(), t.cars[o].v, t.stop_reason(o).key())).collect();
        println!("  kerb {:?} {} ({:.0},{:.0}) stalled {:.0} s {:.1} len {:.1} errand {:?} by {:?} | {} | near: {}", k, kind(w, k), c.pos.x, c.pos.y, c.stalled, c.s, c.length(), c.errand, t.stop_reason(k).by(), lane_text(w, k), near.join(", "));
    }
    for g in t.gridlocks().iter().filter(|g| !g.cycle.is_empty()).take(3) {
        println!("  wait cycle of {} at ({:.0},{:.0}):", g.vehicles, g.points[0].x, g.points[0].y);
        for &m in g.cycle.iter().take(8) {
            let c = &t.cars[m];
            println!("    {:?} {} ({:.0},{:.0}) {} wait {:?} stalled {:.0} entering {} cooldown {:.0} replans {} idx {}/{} | {}", m, kind(w, m), c.pos.x, c.pos.y, t.stop_reason(m).key(), c.wait, c.stalled, c.entering, c.cooldown, c.replans, c.idx, c.route.len(), lane_text(w, m));
        }
    }
    let mut rows: Vec<(CarId, usize, bool)> = heads.iter().map(|(&h, &(n, c))| (h, n, c)).collect();
    rows.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
    for (h, n, cyc) in rows.iter().take(top) {
        let c = &t.cars[*h];
        let r = t.stop_reason(*h);
        let by = r.by().map(|b| format!(" by {:?} {} ({:.0},{:.0}) {}", b, kind(w, b), t.cars[b].pos.x, t.cars[b].pos.y, t.stop_reason(b).key())).unwrap_or_default();
        println!(
            "  {n:4} behind {:?} {} at ({:.0},{:.0}) {}{} |{} stalled {:.0}s entering {} hold {:.0} errand {:?} idx {}/{} | {}",
            h,
            kind(w, *h),
            c.pos.x,
            c.pos.y,
            r.key(),
            if *cyc { " CYCLE" } else { "" },
            by,
            c.stalled,
            c.entering,
            c.hold,
            c.errand,
            c.idx,
            c.route.len(),
            lane_text(w, *h)
        );
        if matches!(r, nd_sim::traffic::StopReason::Pedestrians { .. } | nd_sim::traffic::StopReason::Jaywalker { .. }) {
            for (pid, p) in w.citizens.iter().filter(|(_, p)| p.inside.is_none() && p.pos.distance(c.pos) < 20.0).take(6) {
                let a = format!("{:?}", p.activity);
                println!("      walker {:?} at ({:.1},{:.1}) {}", pid, p.pos.x, p.pos.y, &a[..a.len().min(140)]);
            }
        }
    }
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let src = args.get(1).cloned().expect("save path");
    let hours: u64 = args.get(2).and_then(|s| s.parse().ok()).unwrap_or(24);
    let mut w = World::read_save(&src).expect("load");
    let mut minds = nd_minds::RuleBasedMind::default();
    println!("loaded: day {} {:02}:{:02} people {} treasury {:.0} vehicles {}", w.clock.day(), w.clock.hour(), w.clock.minute_of_day() % 60, w.citizens.len(), w.economy.treasury, w.traffic.cars.len());
    let standing0: Vec<CarId> = w.traffic.cars.iter().filter(|(_, c)| c.v < 0.5).map(|(id, _)| id).collect();
    let long0 = w.traffic.cars.iter().filter(|(_, c)| c.v < 0.5 && c.stalled > 7200.0).count();
    println!("standing in the save: {} (stalled > 2 h by the save: {long0})", standing0.len());
    w.tick(&mut nd_sim::mind::IdleMind);
    let ids: Vec<CarId> = standing0.iter().copied().filter(|&id| w.traffic.cars.get(id).is_some_and(|c| c.v < 0.5)).collect();
    classify(&w, &ids, "standing at load (after one tick)", 25);
    let gl = w.traffic.gridlocks();
    println!("  gridlocks at load: {} ({} vehicles)", gl.len(), gl.iter().map(|g| g.vehicles).sum::<usize>());
    if hours == 0 {
        return;
    }
    let perturb: u64 = std::env::var("PERTURB").ok().and_then(|s| s.parse().ok()).unwrap_or(0);
    for _ in 0..perturb {
        w.tick(&mut nd_sim::mind::IdleMind);
    }
    let end = w.clock.tick + hours * 60;
    let mut still: HashMap<CarId, (nd_sim::Vec2, u64)> = HashMap::new();
    let t0 = std::time::Instant::now();
    while w.clock.tick < end {
        w.tick(&mut minds);
        let tick = w.clock.tick;
        for (id, c) in w.traffic.cars.iter() {
            let e = still.entry(id).or_insert((c.pos, tick));
            if c.pos.distance(e.0) > 1.0 {
                *e = (c.pos, tick);
            }
        }
        still.retain(|id, _| w.traffic.cars.contains_key(*id));
        if tick % 120 == 0 {
            let s2 = still.values().filter(|(_, t)| tick - t >= 120).count();
            let gl = w.traffic.gridlocks();
            println!("day {} {:02}:00 pop {} treasury {:.0} cars {} stuck>2h {s2} gridlocks {} | {:.0}s", w.clock.day(), w.clock.hour(), w.citizens.len(), w.economy.treasury, w.traffic.cars.len(), gl.len(), t0.elapsed().as_secs_f32());
            if s2 >= 30 {
                let ids: Vec<CarId> = still.iter().filter(|(_, (_, t))| tick - t >= 120).map(|(&id, _)| id).collect();
                classify(&w, &ids, "not moved for 2 h now", 8);
            }
        }
    }
    let tick = w.clock.tick;
    let ids: Vec<CarId> = still.iter().filter(|(_, (_, t))| tick - t >= 120).map(|(&id, _)| id).collect();
    classify(&w, &ids, "not moved for 2 h at the end", 25);
    println!("end: day {} people {} treasury {:.0} stuck>2h {} took {:.0}s", w.clock.day(), w.citizens.len(), w.economy.treasury, ids.len(), t0.elapsed().as_secs_f32());
}
