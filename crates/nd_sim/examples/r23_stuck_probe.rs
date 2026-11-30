//! [r23-fix] Harvey's flag 3 of 2026-11-30: people "stuck" standing about
//! on an elevated path. Loads a save, ticks it, and counts the people
//! standing about because their last trip found no way (`stuck_for`): how
//! many, where, why, and how many of those stand under or on a raised way.
//!
//! `cargo run -p nd_sim --example r23_stuck_probe --profile fast -- <save> [ticks] [show]`
use nd_minds::{HybridMind, MockBackend};
use nd_sim::World;
use std::collections::BTreeMap;

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let mut w = World::read_save(&args[1]).expect("load");
    let ticks: usize = args.get(2).and_then(|s| s.parse().ok()).unwrap_or(120);
    let show: usize = args.get(3).and_then(|s| s.parse().ok()).unwrap_or(10);
    let mut minds = HybridMind::new(Box::new(MockBackend::default()));
    let t0 = w.clock.tick;
    let mut peak = 0usize;
    let mut sum = 0usize;
    let mut samples = 0usize;
    let mut failed_total = 0usize;
    let mut last_failed_tick = w.connectivity.failed.back().map_or(0, |f| f.tick);
    let mut whys: BTreeMap<String, usize> = BTreeMap::new();
    for k in 0..ticks {
        w.tick(&mut minds);
        for f in w.connectivity.failed.iter().filter(|f| f.tick > last_failed_tick) {
            failed_total += 1;
            let key = f.why.split(':').next().unwrap_or("").chars().take(60).collect::<String>();
            *whys.entry(key).or_default() += 1;
        }
        last_failed_tick = w.connectivity.failed.back().map_or(last_failed_tick, |f| f.tick.max(last_failed_tick));
        if k % 10 == 9 {
            let n = w.citizens.iter().filter(|(id, _)| w.stuck_for(*id).is_some()).count();
            peak = peak.max(n);
            sum += n;
            samples += 1;
        }
    }
    let stuck: Vec<_> = w.citizens.iter().filter_map(|(id, c)| w.stuck_for(id).map(|b| (id, c, b))).collect();
    let mut raised = 0;
    let mut cut_home = 0;
    let mut by_target: BTreeMap<String, usize> = BTreeMap::new();
    for (i, (id, c, b)) in stuck.iter().enumerate() {
        let g = w.ground_height(c.pos);
        let s = w.surface_height(c.pos);
        let up = s - g > 2.0;
        raised += up as usize;
        let bl = w.buildings.get(*b);
        let cut = bl.is_some_and(|x| w.lot_cut_off(x.lot, nd_sim::world::connectivity::Net::Walk));
        let home = c.home == Some(*b);
        cut_home += (cut && home) as usize;
        let name = bl.map_or("-".to_string(), |x| x.name.clone());
        *by_target.entry(format!("{name}{}", if cut { " (cut off)" } else { "" })).or_default() += 1;
        if i < show {
            let node = w.walk.nearest_within(c.pos, 20.0);
            let comp = node.and_then(|n| w.walk.component(n));
            println!(
                "  {:?} {} at ({:.0},{:.0}) ground {:.1} surface {:.1}{} -> {} home {} cut {} | node {:?} comp {:?} main {:?} | {}",
                id, c.name, c.pos.x, c.pos.y, g, s, if up { " RAISED" } else { "" }, name, home, cut, node, comp, w.connectivity.walk_main, c.thought
            );
        }
    }
    println!(
        "day {} ticks {}..{}: stuck now {} (under/on a raised way {}, target a cut-off home {}), mean {:.1} peak {} over samples; failed trips {}",
        w.clock.day(),
        t0,
        w.clock.tick,
        stuck.len(),
        raised,
        cut_home,
        sum as f32 / samples.max(1) as f32,
        peak,
        failed_total
    );
    for (k, v) in whys.iter().filter(|(_, v)| **v > 0) {
        println!("  why {v:5}  {k}");
    }
    let mut t: Vec<_> = by_target.into_iter().collect();
    t.sort_by(|a, b| b.1.cmp(&a.1));
    for (k, v) in t.iter().take(12) {
        println!("  target {v:4}  {k}");
    }
    println!("walk-cut lots {}", w.connectivity.walk_cut.len());
    let cut_res: usize = w.buildings.values().filter(|b| w.home_cut_off(b)).map(|b| b.residents.len()).sum();
    println!("population {} treasury {:.0} households {} living in cut-off homes {}", w.citizens.len(), w.economy.treasury, w.households.len(), cut_res);
    // AREA=x0,y0,x1,y1: the ways there, their levels and walk components.
    if let Ok(a) = std::env::var("AREA") {
        let v: Vec<f32> = a.split(',').filter_map(|s| s.parse().ok()).collect();
        let inside = |p: nd_sim::Vec2| p.x >= v[0] && p.y >= v[1] && p.x <= v[2] && p.y <= v[3];
        for (sid, s) in w.roads.alive_segments() {
            let (pa, pb) = w.roads.segment_points(sid);
            if !inside(pa) && !inside(pb) {
                continue;
            }
            let ca = w.walk.nearest_within(pa, 6.0).map(|n| (n, w.walk.component(n), w.walk.nodes[n as usize].lifted));
            let cb = w.walk.nearest_within(pb, 6.0).map(|n| (n, w.walk.component(n), w.walk.nodes[n as usize].lifted));
            println!(
                "  SEG {:?} {:?} ({:.0},{:.0})L{:.1} n{} -> ({:.0},{:.0})L{:.1} n{} viaduct {} bridge {} ramp {} | walk a {:?} b {:?}",
                sid, s.kind, pa.x, pa.y, w.roads.node(s.a).level, w.roads.node(s.a).segments.len(), pb.x, pb.y, w.roads.node(s.b).level, w.roads.node(s.b).segments.len(), s.viaduct, s.bridge, s.ramp, ca, cb
            );
        }
        for (id, c) in w.citizens.iter() {
            if c.inside.is_none() && inside(c.pos) {
                println!("  CIT {:?} {} ({:.0},{:.0}) g {:.1} s {:.1} act {} stuck {:?}", id, c.name, c.pos.x, c.pos.y, w.ground_height(c.pos), w.surface_height(c.pos), w.activity_line(id), w.stuck_for(id).and_then(|b| w.buildings.get(b)).map(|b| b.name.clone()));
            }
        }
    }
    if std::env::var("LOTS").is_ok() {
        for &l in &w.connectivity.walk_cut {
            let lot = &w.lots[l];
            let Some(b) = lot.building.and_then(|b| w.buildings.get(b)) else { continue };
            let s = w.roads.try_segment(lot.front_segment);
            let (na, nb) = s.map_or((0.0, 0.0), |s| (w.roads.node(s.a).level, w.roads.node(s.b).level));
            let comps: Vec<(u32, Option<u32>, bool, bool, f32)> = w
                .walk
                .nodes
                .iter()
                .enumerate()
                .filter(|(_, n)| n.lot == Some(l) || n.near.contains(&l))
                .map(|(i, n)| (i as u32, w.walk.component(i as u32), n.lot == Some(l), n.lifted, n.level))
                .take(8)
                .collect();
            println!(
                "  LOT {:?} {} res {} at ({:.0},{:.0}) front {:?} {:?} levels {:.1}/{:.1} street {} | nodes(id,comp,own,lifted,level) {:?}",
                l,
                b.name,
                b.residents.len(),
                lot.center.x,
                lot.center.y,
                lot.front_segment,
                s.map(|s| s.kind),
                na,
                nb,
                s.is_some_and(|s| s.is_street()),
                comps
            );
        }
    }
}
