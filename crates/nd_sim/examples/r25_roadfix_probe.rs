//! [r25-roadfix] Probe on Harvey's day-108 island city (the Cinder Circus
//! junction) and any other save: who the drivers by the ring brake for, the
//! ring's queue and the vehicles through it, a Bulldoze click, a corner
//! drag on Nakamura Boulevard (gesture 9), and a game day's numbers. Uses
//! only API that main had before r25-roadfix, so the same file builds the
//! "before" numbers on main.
//! `cargo run --profile fast -p nd_sim --example r25_roadfix_probe -- <save.ron> <mode> [args]`
//! modes: riders [ticks] | ring [ticks] [skip] | map [r] | bulldoze x y | drag x y | day [days]

use nd_minds::RuleBasedMind;
use nd_sim::citizens::Activity;
use nd_sim::traffic::StopReason;
use nd_sim::{GestureId, SegmentId, Vec2, World};
use std::collections::{BTreeMap, BTreeSet};

const CENTRE: Vec2 = Vec2::new(-838.9, 562.9);
const RADIUS: f32 = 63.0;

fn on_ring(p: Vec2) -> bool {
    (p.distance(CENTRE) - RADIUS).abs() < 9.0
}

fn riders(w: &mut World, ticks: u32) {
    let mut m = RuleBasedMind::default();
    let mut kinds: BTreeMap<String, u32> = BTreeMap::new();
    let mut shown = BTreeSet::new();
    for _ in 0..ticks {
        w.tick(&mut m);
        let ids: Vec<_> = w.traffic.cars.keys().collect();
        for id in ids {
            let car = &w.traffic.cars[id];
            if car.pos.distance(CENTRE) > 260.0 {
                continue;
            }
            let StopReason::Jaywalker { crossing: Some(cr) } = w.traffic.stop_reason(id) else { continue };
            let c = &w.walk.crossings[cr as usize];
            let occ: Vec<_> = w.peds.occupants.iter().filter(|x| x.0 == cr).map(|x| x.1).collect();
            for p in occ {
                let Some(ci) = w.citizens.get(p) else { continue };
                let (raised, lvl, leg) = match &ci.activity {
                    Activity::Traveling { path, idx, .. } if *idx > 0 && *idx < path.len() => {
                        let (a, b) = (path[*idx - 1], path[*idx]);
                        (w.leg_raised(a, b), w.walk.level_on_leg(a, b, ci.pos), format!("({:.1},{:.1})->({:.1},{:.1})", a.x, a.y, b.x, b.y))
                    }
                    _ => (false, 0.0, "-".into()),
                };
                if shown.insert(p) && shown.len() <= 6 {
                    if let Activity::Traveling { path, idx, .. } = &ci.activity {
                        let pts: Vec<String> = path.iter().enumerate().filter(|(_, q)| q.distance(c.mid) < 45.0).map(|(i, q)| format!("{}{i}:({:.1},{:.1})L{:.1}", if i == *idx { ">" } else { "" }, q.x, q.y, w.walk.level_at_node(*q))).collect();
                        println!("  rider {:?} at ({:.1},{:.1}) path near: {}", p, ci.pos.x, ci.pos.y, pts.join(" "));
                    }
                }
                let key = format!("{:?} bridged {} closed {} raised {raised}", ci.mode, c.bridged, c.closed);
                *kinds.entry(key.clone()).or_default() += 1;
                println!("t{} car at ({:.0},{:.0}) cr {cr} mid ({:.1},{:.1}) {key} lvl {lvl:.1} d {:.1} leg {leg}", w.clock.tick, car.pos.x, car.pos.y, c.mid.x, c.mid.y, ci.pos.distance(c.mid));
            }
        }
    }
    println!("summary:");
    for (k, n) in kinds {
        println!("  {n:5}  {k}");
    }
}

/// The ring's cars and queue every tick for `ticks` (after `skip` ticks
/// run first), the vehicles that went through it, and the stop reasons
/// near it.
fn ring(w: &mut World, ticks: u32, skip: u32) {
    let mut m = RuleBasedMind::default();
    for _ in 0..skip {
        w.tick(&mut m);
    }
    let mut cars_sum = 0usize;
    let mut queued_sum = 0usize;
    let mut queued_max = 0usize;
    let mut reasons: BTreeMap<&'static str, u32> = BTreeMap::new();
    let mut was_on: BTreeSet<nd_sim::traffic::CarId> = BTreeSet::new();
    let mut through: BTreeSet<nd_sim::traffic::CarId> = BTreeSet::new();
    let mut last = (0, 0);
    let from = w.clock.tick;
    for _ in 0..ticks {
        w.tick(&mut m);
        let mut cars = 0;
        let mut queued = 0;
        let mut now_on = BTreeSet::new();
        for (id, c) in w.traffic.cars.iter() {
            if on_ring(c.pos) {
                cars += 1;
                queued += (c.v < 1.0) as usize;
                now_on.insert(id);
            } else if was_on.contains(&id) && c.pos.distance(CENTRE) > RADIUS + 9.0 {
                through.insert(id);
            }
            if c.pos.distance(CENTRE) < 160.0 && c.v < 1.0 {
                *reasons.entry(w.traffic.stop_reason(id).key()).or_default() += 1;
            }
        }
        was_on.extend(now_on);
        cars_sum += cars;
        queued_sum += queued;
        queued_max = queued_max.max(queued);
        last = (cars, queued);
    }
    let n = ticks.max(1) as f32;
    println!(
        "ring over {ticks} ticks from t{from} ({}): cars avg {:.1}, queued avg {:.1} max {queued_max}, at the end {}/{}; through {}",
        clock(w, from),
        cars_sum as f32 / n,
        queued_sum as f32 / n,
        last.0,
        last.1,
        through.len()
    );
    println!("  standing within 160 m, by reason (car-ticks): {reasons:?}");
}

fn clock(_w: &World, tick: u64) -> String {
    let per_day = nd_sim::clock::MINUTES_PER_DAY;
    let m = tick % per_day;
    format!("day {} {:02}:{:02}", tick / per_day, m / 60, m % 60)
}

fn map(w: &World, at: Vec2, r: f32) {
    for sid in w.roads.segments_near(at, r) {
        let s = w.roads.segment(sid);
        let (a, b) = w.roads.segment_points(sid);
        let (la, lb) = (w.roads.node(s.a).level, w.roads.node(s.b).level);
        println!("seg {} n{}->n{} {:?} {}/{} ring {} ({:.1},{:.1})@{la:.1} -> ({:.1},{:.1})@{lb:.1} h {:.1}..{:.1}", sid.0, s.a.0, s.b.0, s.kind, s.lanes_fwd, s.lanes_bwd, s.ring, a.x, a.y, b.x, b.y, w.road_height(sid, 0.0), w.road_height(sid, 1.0));
    }
    for (i, c) in w.walk.crossings.iter().enumerate() {
        if c.mid.distance(at) > r {
            continue;
        }
        let (a, b) = (w.walk.nodes[c.a as usize].pos, w.walk.nodes[c.b as usize].pos);
        println!("crossing {i} seg {} node {:?} {:?} mid ({:.1},{:.1}) ends ({:.1},{:.1})-({:.1},{:.1}) bridged {} closed {}", c.segment.0, c.node.map(|n| n.0), c.kind, c.mid.x, c.mid.y, a.x, a.y, b.x, b.y, c.bridged, c.closed);
    }
    for f in &w.walk.footbridges {
        if f.top[0].distance(at) > r {
            continue;
        }
        println!("footbridge over {} top ({:.1},{:.1})-({:.1},{:.1}) foot ({:.1},{:.1})-({:.1},{:.1}) level {:.1} joined {:?}", f.crossing, f.top[0].x, f.top[0].y, f.top[1].x, f.top[1].y, f.foot[0].x, f.foot[0].y, f.foot[1].x, f.foot[1].y, f.level, f.joined);
    }
}

/// The piece a Bulldoze click at `p` lands on, as the app's
/// `road_select::pick` does (not inside a junction; the upper level).
fn pick(w: &World, p: Vec2) -> Option<SegmentId> {
    if w.junction_at(p, 0.0).is_some() {
        return None;
    }
    let reach = Vec2::splat(16.0);
    w.roads
        .segments_in_box(p - reach, p + reach)
        .filter_map(|sid| {
            let s = w.roads.segment(sid);
            let (a, b) = w.roads.segment_points(sid);
            let (t, q) = nd_sim::geom::project_on_segment(p, a, b);
            let d = q.distance(p);
            if d > s.half_width() + 0.6 || s.tunnel {
                return None;
            }
            Some((w.road_height(sid, t), d, sid))
        })
        .max_by(|x, y| x.0.total_cmp(&y.0).then(y.1.total_cmp(&x.1)).then(y.2.cmp(&x.2)))
        .map(|(_, _, sid)| sid)
}

fn lost_report(w: &World, line: &[Vec2]) {
    let check = w.active_project_check();
    let impact = w.plan_impact(&check);
    let (homes, jobs, people, _) = nd_sim::PlanImpact::totals(&impact.lost);
    println!("  plan check: {} buildings lost, {homes} homes, {jobs} jobs, {people} people; refusal {:?}", impact.lost.len(), check.refusal);
    let mut rows: Vec<(f32, String)> = impact.lost.iter().map(|r| (nd_sim::geom::distance_to_polyline(r.at, line), format!("{} ({:.0},{:.0}) {} homes, why: {}", r.name, r.at.x, r.at.y, r.homes, r.why))).collect();
    rows.sort_by(|a, b| a.0.total_cmp(&b.0));
    for (d, r) in rows {
        println!("    {d:5.0} m from the road: {r}");
    }
}

fn bulldoze(w: &mut World, p: Vec2) {
    let id = GestureId(9);
    let piece = pick(w, p);
    let line = w.gesture(id).unwrap().road_polyline();
    let span = w.road_piece_span(id, piece, p);
    let total: f32 = line.windows(2).map(|x| x[0].distance(x[1])).sum();
    println!("bulldoze click {p:?}: picked {:?}; span {span:?} of {total:.1} m", piece.map(|s| s.0));
    let Some((a, b)) = span else { return };
    let left = w.remove_road_piece(id, a, b);
    println!("  takes {:.1} m, roads left {left}", b - a);
    lost_report(w, &line);
}

fn drag(w: &mut World, to: Vec2) {
    let id = GestureId(9);
    let line = w.gesture(id).unwrap().road_polyline();
    let mut g = w.gesture(id).unwrap();
    g.move_point(1, to);
    w.set_gesture(id, g, true);
    println!("drag Nakamura Boulevard's corner to {to:?}");
    lost_report(w, &line);
    let standing: Vec<nd_sim::BuildingId> = w.buildings.iter().filter(|(_, b)| b.demolition.is_none()).map(|(id, _)| id).collect();
    let pieces = |w: &World| -> Vec<(Vec2, Vec2, f32, bool)> { w.roads.alive_segments().map(|(sid, s)| { let (a, b) = w.roads.segment_points(sid); (a, b, s.half_width(), s.is_street()) }).collect() };
    let before = pieces(w);
    let far_lots: Vec<(String, Vec<Vec2>, Vec2)> = { let c = w.active_project_check(); c.lost.iter().filter_map(|b| w.buildings.get(*b).and_then(|x| w.lots.get(x.lot).map(|l| (x.name.clone(), l.polygon.clone(), l.center)))).filter(|(_, _, p)| nd_sim::geom::distance_to_polyline(*p, &line) > 55.0).collect() };
    let far: Vec<Vec2> = { let c = w.active_project_check(); c.lost.iter().filter_map(|b| w.buildings.get(*b).and_then(|x| w.lots.get(x.lot)).map(|l| l.center)).filter(|p| nd_sim::geom::distance_to_polyline(*p, &line) > 55.0).collect() };
    let t = std::time::Instant::now();
    let r = w.try_implement();
    println!("  implement {:?} in {:.2}s", r.is_ok(), t.elapsed().as_secs_f32());
    let mut by: BTreeMap<String, u32> = BTreeMap::new();
    for b in standing {
        if let Some(d) = w.buildings.get(b).and_then(|x| x.demolition.as_ref()) {
            *by.entry(format!("{:?}", d.reason)).or_default() += 1;
        } else if !w.buildings.contains_key(b) {
            *by.entry("removed".into()).or_default() += 1;
        }
    }
    println!("  pulled down at implement, by reason: {by:?}");
    for (name, poly, at) in &far_lots {
        let area = |p: &[Vec2]| nd_sim::geom::polygon_area(p).abs();
        let near = w.lots.values().filter(|l| l.contains(*at) || l.center.distance(*at) < 8.0).map(|l| {
            let shift = poly.iter().map(|p| l.polygon.iter().map(|q| q.distance(*p)).fold(f32::MAX, f32::min)).fold(0.0f32, f32::max);
            let b = l.building.and_then(|b| w.buildings.get(b));
            let floors = b.map_or(0, |b| b.floors);
            format!("demolition {:?} floors {floors} pillars_on {} deck_cap {:?}; lot at ({:.0},{:.0}) holds {:?} contains {} area {:.0} vs {:.0}, outline shift {:.1}, fronts {}", b.and_then(|b| b.demolition.as_ref().map(|d| d.reason)), w.pillars_on(&l.polygon), w.lots.iter().find(|(_, x)| x.center == l.center).and_then(|(id, _)| w.deck_cap(id)), l.center.x, l.center.y, l.building.map(|b| w.buildings.get(b).map(|x| x.name.clone())), l.contains(*at), area(&l.polygon), area(poly), shift, nd_sim::zoning::fronts_a_way(&l.polygon, &w.roads))
        }).collect::<Vec<_>>();
        println!("    far loss {name} at ({:.0},{:.0}): {near:?}", at.x, at.y);
    }
    // Pieces that changed near the far losses, and how far their ends moved.
    let after = pieces(w);
    let same = |x: &(Vec2, Vec2, f32, bool), y: &(Vec2, Vec2, f32, bool)| (x.0 == y.0 && x.1 == y.1) || (x.0 == y.1 && x.1 == y.0);
    for g in before.iter().filter(|g| !after.iter().any(|h| same(g, h))) {
        let mid = (g.0 + g.1) * 0.5;
        if !far.iter().any(|p| nd_sim::geom::distance_to_polyline(*p, &[g.0, g.1]) < 140.0) {
            continue;
        }
        let best = after.iter().filter(|h| !before.iter().any(|x| same(x, h))).map(|h| (h, g.0.distance(h.0).max(g.1.distance(h.1)).min(g.0.distance(h.1).max(g.1.distance(h.0))))).min_by(|a, b| a.1.total_cmp(&b.1));
        println!("    gone piece ({:.1},{:.1})-({:.1},{:.1}) len {:.0} hw {:.1} street {} mid ({:.0},{:.0}); nearest new piece ends moved {:?}", g.0.x, g.0.y, g.1.x, g.1.y, g.0.distance(g.1), g.2, g.3, mid.x, mid.y, best.map(|b| (b.1, b.0 .2, b.0 .0.distance(b.0 .1))));
    }
}

/// One game day at a time: population, treasury, tick time, and the
/// vehicles stopped for a crossing a footbridge replaced (car-ticks).
fn day(w: &mut World, days: u32) {
    let mut m = RuleBasedMind::default();
    let per_day = nd_sim::clock::MINUTES_PER_DAY;
    for d in 1..=days {
        let t0 = std::time::Instant::now();
        let mut slowest = 0.0f32;
        let mut under = 0u64;
        let mut stops = 0u64;
        for _ in 0..per_day {
            let t = std::time::Instant::now();
            w.tick(&mut m);
            slowest = slowest.max(t.elapsed().as_secs_f32());
            for id in w.traffic.cars.keys() {
                let cr = match w.traffic.stop_reason(id) {
                    StopReason::Pedestrians { crossing: Some(cr) } | StopReason::Jaywalker { crossing: Some(cr) } => cr,
                    _ => continue,
                };
                stops += 1;
                if w.walk.crossings.get(cr as usize).is_some_and(|c| c.bridged || c.closed) {
                    under += 1;
                }
            }
        }
        let secs = t0.elapsed().as_secs_f32();
        println!(
            "day {d} ({}): population {} treasury {:.0} | tick {:.1} ms avg, {:.0} ms slowest | stops for people (car-ticks) {stops}, at crossings under footbridges or closed {under}",
            clock(w, w.clock.tick),
            w.citizens.len(),
            w.economy.treasury,
            secs * 1000.0 / per_day as f32,
            slowest * 1000.0
        );
    }
}

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let t = std::time::Instant::now();
    let mut w = World::from_save_bytes(&std::fs::read(&a[1]).unwrap()).expect("load");
    println!("loaded {} in {:.1}s: {} tick {}", a[1], t.elapsed().as_secs_f32(), clock(&w, w.clock.tick), w.clock.tick);
    let num = |i: usize| a.get(i).and_then(|s| s.parse::<f32>().ok());
    match a.get(2).map(String::as_str) {
        Some("riders") => riders(&mut w, num(3).unwrap_or(60.0) as u32),
        Some("ring") => ring(&mut w, num(3).unwrap_or(60.0) as u32, num(4).unwrap_or(0.0) as u32),
        Some("map") => map(&w, Vec2::new(-774.0, 580.0), num(3).unwrap_or(25.0)),
        Some("bulldoze") => bulldoze(&mut w, Vec2::new(num(3).unwrap(), num(4).unwrap())),
        Some("drag") => drag(&mut w, Vec2::new(num(3).unwrap(), num(4).unwrap())),
        Some("day") => day(&mut w, num(3).unwrap_or(1.0) as u32),
        _ => println!("riders | ring [ticks] [skip] | map [r] | bulldoze x y | drag x y | day [days]"),
    }
}
