//! [r41-rail] One game day of a city's railway, before and after double
//! track: passenger runs and freight trains each way, train riders, rail
//! imports against rail orders sent by road, level crossing closures (the
//! longest), trains held (the longest), population, treasury and tick time.
//! Written so it builds on main too (no fields only this branch has).
//!
//! cargo run --profile fast -p nd_sim --features probes --example r41_rail_day -- [--hours N] <save.ron>...

use nd_minds::{HybridMind, MockBackend};
use nd_sim::rail::{TrainId, TrainKind};
use nd_sim::{MindProvider, World};
use std::collections::{BTreeMap, BTreeSet};
use std::time::Instant;

fn main() {
    let mut hours: u64 = 24;
    let mut layout = false;
    let mut cities: Vec<String> = Vec::new();
    let mut args = std::env::args().skip(1);
    while let Some(a) = args.next() {
        match a.as_str() {
            "--layout" => layout = true,
            "--hours" => hours = args.next().and_then(|v| v.parse().ok()).expect("--hours N"),
            _ => cities.push(a),
        }
    }
    for city in &cities {
        let mut minds: Box<dyn MindProvider> = Box::new(HybridMind::new(Box::new(MockBackend::default())));
        let mut w = World::read_save(city).unwrap_or_else(|e| panic!("{city}: {e}"));
        let tracks = w.roads.segments.iter().filter(|s| s.alive && s.is_rail()).fold(BTreeMap::new(), |mut m, s| {
            *m.entry(s.lanes_fwd + s.lanes_bwd).or_insert(0u32) += 1;
            m
        });
        if layout {
            for (_, b) in w.buildings.iter() {
                let Some(l) = &b.rail else { continue };
                let seg = w.roads.try_segment(l.segment);
                let trunk = seg.is_some_and(|s| w.on_trunk(w.roads.node(s.a).pos) && w.on_trunk(w.roads.node(s.b).pos));
                println!("  facility {:?} {:?} centre ({:.0},{:.0}) on trunk {} works {}", l.kind, b.name, l.centre().x, l.centre().y, trunk, l.works());
                if let Some(pts) = w.lots.get(b.lot).and_then(|lot| l.loading_track(&lot.polygon)) {
                    let len = nd_sim::rail::path_length(&pts);
                    let (t0, t1) = nd_sim::rail::turnout_lengths(&pts);
                    println!("    loading track {len:.0} m, between turnouts {:.0} m, turnouts at {:?}", len - t0 - t1, l.loading);
                }
            }
            for c in &w.level_crossings.list {
                println!("  crossing ({:.0},{:.0}) on trunk {} guard {:?}", c.pos.x, c.pos.y, w.on_trunk(c.pos), c.guard);
            }
            let (mut trunk_m, mut other_m) = (0.0f32, 0.0f32);
            for s in w.roads.segments.iter().filter(|s| s.alive && s.is_rail()) {
                let (a, b) = (w.roads.node(s.a).pos, w.roads.node(s.b).pos);
                if w.on_trunk(a) && w.on_trunk(b) { trunk_m += a.distance(b) } else { other_m += a.distance(b) }
            }
            println!("  rail meters: trunk {trunk_m:.0} other {other_m:.0}, bridges {}", w.roads.segments.iter().filter(|s| s.alive && s.is_rail() && s.bridge).count());
        }
        let pop0 = w.citizens.len();
        let treasury0 = w.economy.treasury;
        let mut seen: BTreeSet<TrainId> = w.rail.trains.keys().collect();
        // (kind, east) -> count
        let mut runs: BTreeMap<(&str, &str), u32> = BTreeMap::new();
        let (mut riders, mut last_riders) = (0u32, w.rail.stats.riders_today);
        let (mut rail_in, mut last_in) = (0.0f32, w.rail.stats.freight_in_today);
        let mut ordered = 0.0f32;
        let mut by_road = 0.0f32;
        let closures0: u32 = w.level_crossings.list.iter().map(|c| c.closures).sum();
        let held0: u32 = w.level_crossings.list.iter().map(|c| c.trains_held).sum();
        let mut longest_closure = 0.0f32;
        let mut longest_at = nd_sim::Vec2::ZERO;
        let mut last_dump = 0.0f32;
        let mut held_for: BTreeMap<TrainId, u32> = BTreeMap::new();
        let mut holds: BTreeMap<TrainId, (u32, String)> = BTreeMap::new();
        let mut longest_held = 0u32;
        let mut most_trains = 0usize;
        let mut dump = true;
        let mut times: Vec<f64> = Vec::new();
        let key = |o: &nd_sim::rail::RailOrder| (o.since, o.cargo.amount.to_bits(), o.cargo.to);
        for _ in 0..hours * 60 {
            let before: BTreeMap<_, f32> = w.rail.orders.iter().map(|o| (key(o), o.cargo.amount)).collect();
            let t = Instant::now();
            w.tick(&mut *minds);
            times.push(t.elapsed().as_secs_f64() * 1000.0);
            w.drain_events();
            let after: BTreeSet<_> = w.rail.orders.iter().map(key).collect();
            ordered += w.rail.orders.iter().filter(|o| !before.contains_key(&key(o))).map(|o| o.cargo.amount).sum::<f32>();
            let mut loaded = 0.0f32;
            for (id, t) in &w.rail.trains {
                if seen.insert(id) {
                    let east = t.poly.first().map(|p| p.x).unwrap_or(0.0) <= t.poly.last().map(|p| p.x).unwrap_or(0.0);
                    let kind = if t.kind == TrainKind::Passenger { "passenger" } else { "freight" };
                    *runs.entry((kind, if east { "east" } else { "west" })).or_insert(0) += 1;
                    loaded += t.cargo.iter().map(|c| c.amount).sum::<f32>();
                }
            }
            let gone: f32 = before.iter().filter(|(k, _)| !after.contains(k)).map(|(_, a)| *a).sum();
            by_road += (gone - loaded).max(0.0);
            let r = w.rail.stats.riders_today;
            riders += if r >= last_riders { r - last_riders } else { r };
            last_riders = r;
            let f = w.rail.stats.freight_in_today;
            rail_in += if f >= last_in { f - last_in } else { f };
            last_in = f;
            for c in &w.level_crossings.list {
                if c.closure_seconds > longest_closure {
                    longest_closure = c.closure_seconds;
                    longest_at = c.pos;
                    if c.closure_seconds > 150.0 && c.closure_seconds - last_dump > 60.0 {
                        last_dump = c.closure_seconds;
                        eprintln!("crossing ({:.0},{:.0}) closed {:.0} s at minute {}:", c.pos.x, c.pos.y, c.closure_seconds, w.clock.tick);
                        for (oid, o) in &w.rail.trains {
                            let near = (0..=20).any(|k| nd_sim::rail::point_along(&o.poly, o.s - o.length() * k as f32 / 20.0).0.distance(c.pos) < 400.0);
                            if near {
                                eprintln!("  {oid:?} {:?} west {} s {:.0} head ({:.0},{:.0}) v {:.1} held {} state {:?} hold {:?} branch {:?} reserved {:?} stops {:?} next_stop {}", o.kind, o.westbound, o.s, o.head().x, o.head().y, o.v, o.held, w.rail.state(oid), o.hold_point(), o.branch, o.turn.reserved, o.stops.iter().map(|x| x.1.round()).collect::<Vec<_>>(), o.next_stop);
                            }
                        }
                    }
                }
            }
            most_trains = most_trains.max(w.rail.trains.len());
            for (id, t) in &w.rail.trains {
                let h = held_for.entry(id).or_insert(0);
                if t.held {
                    *h += 1;
                    // [second pass] Why: the state, and the claim it waits for.
                    let why = format!("{:?} {} west {} at ({:.0},{:.0}) s {:.0}/{:.0} next claim {:?} reserved {:?} state {:?}", t.kind, if t.turn.reserved.is_none() && t.next_shunt().is_some() { "claim" } else { "-" }, t.westbound, t.head().x, t.head().y, t.s, t.total(), t.next_shunt().map(|i| (t.turn.shunts[i].from.round(), t.turn.shunts[i].to.round(), t.turn.shunts[i].wait.round())), t.turn.reserved, w.rail.state(id));
                    let by: Vec<String> = w.rail.trains.iter().filter(|(oid, _)| *oid != id).filter_map(|(oid, o)| {
                        let i = o.turn.reserved?;
                        let sh = &o.turn.shunts[i as usize];
                        w.rail.shunt_hold(id, oid, sh).map(|at| format!("[{oid:?} {:?} west {} s {:.0} len {:.0} shunt {:.0}..{:.0} dwelling {} state {:?} hold at {at:.0}]", o.kind, o.westbound, o.s, o.length(), sh.from, sh.to, o.dwelling_at().is_some(), w.rail.state(oid)))
                    }).collect();
                    let why = format!("{why} by {}", by.join(" "));
                    if *h > 3 && holds.get(&id).is_none_or(|x| x.0 < *h) {
                        holds.insert(id, (*h, why));
                    }
                    longest_held = longest_held.max(*h);
                    if *h == 30 && dump {
                        dump = false;
                        eprintln!("held 30 min at minute {}: {id:?}", w.clock.tick);
                        for (oid, o) in &w.rail.trains {
                            let sh: Vec<String> = o.turn.shunts.iter().map(|x| format!("{:.0}..{:.0}", x.from, x.to)).collect();
                            eprintln!("  {oid:?} {:?} s {:.0}/{:.0} head ({:.0},{:.0}) v {:.1} held {} state {:?} hold {:?} branch {:?} reserved {:?} next {:?} claims [{}] stops {:?} next_stop {}", o.kind, o.s, o.total(), o.head().x, o.head().y, o.v, o.held, w.rail.state(oid), o.hold_point(), o.branch, o.turn.reserved, o.next_shunt(), sh.join(" "), o.stops.iter().map(|x| x.1.round()).collect::<Vec<_>>(), o.next_stop);
                        }
                    }
                } else {
                    *h = 0;
                }
            }
        }
        let closures: u32 = w.level_crossings.list.iter().map(|c| c.closures).sum::<u32>() - closures0;
        let held: u32 = w.level_crossings.list.iter().map(|c| c.trains_held).sum::<u32>() - held0;
        let mean = times.iter().sum::<f64>() / times.len().max(1) as f64;
        let mut s = times.clone();
        s.sort_by(f64::total_cmp);
        let p95 = s.get((s.len().max(1) - 1) * 95 / 100).copied().unwrap_or(0.0);
        let get = |k: &str, d: &str| runs.get(&(k, d)).copied().unwrap_or(0);
        println!("{city}: rail pieces by tracks {tracks:?}, crossings {}", w.level_crossings.list.len());
        println!(
            "  passenger runs east {} west {} | freight east {} west {} | riders {} | rail imports in {:.0} u, ordered {:.0} u, rail orders sent by road {:.0} u | crossing closures {} longest {:.0} s, trains held at crossings {} | longest held train {} min | most trains out {} | routes refused {}",
            get("passenger", "east"), get("passenger", "west"), get("freight", "east"), get("freight", "west"), riders, rail_in, ordered, by_road, closures, longest_closure, held, longest_held, most_trains, w.rail.stats.routes_refused
        );
        println!("  longest closure at ({:.0},{:.0})", longest_at.x, longest_at.y);
        let mut hs: Vec<_> = holds.values().cloned().collect();
        hs.sort_by(|a, b| b.0.cmp(&a.0));
        for (n, why) in hs.iter().take(6) {
            println!("  held {n} min: {why}");
        }
        println!("  pop {} -> {} | treasury {:.0} -> {:.0} | tick mean {mean:.2} ms p95 {p95:.1}", pop0, w.citizens.len(), treasury0, w.economy.treasury);
    }
}
