//! [r18-bikes] Probe: load a save, run `hours`, report the day's numbers
//! (population, treasury, bike trips done, mean bike trip minutes, riders
//! still for an hour at the end) and, with `SPOT=x,y`, the riders near
//! that spot every `EVERY` ticks (level, held, waiting, next points).
//!
//! cargo run --profile fast -p nd_sim --example r18_bikes_probe -- save.ron [hours]

use nd_sim::citizens::{Activity, CitizenId, TravelMode};
use nd_sim::{Vec2, World};
use std::collections::HashMap;

fn spot_dump(w: &World, at: Vec2, r: f32) {
    let mut rows = Vec::new();
    for (id, c) in w.citizens.iter() {
        if c.mode != TravelMode::Bike || !c.activity.is_traveling() || c.pos.distance(at) > r {
            continue;
        }
        let Activity::Traveling { path, idx, .. } = &c.activity else { continue };
        let lvl = w.walker_level(c, c.pos);
        let rider = w.peds.riders.get(&id);
        let mut blocker = String::new();
        if let Some(&t) = path.get(*idx) {
            let d = (t - c.pos).normalize_or_zero();
            for (o, oc) in w.citizens.iter() {
                if o == id || oc.mode != TravelMode::Bike || !oc.activity.is_traveling() || w.walker_level(oc, oc.pos) > 0.3 {
                    continue;
                }
                let rel = oc.pos - c.pos;
                let along = rel.dot(d);
                let (hs, hc) = oc.heading.sin_cos();
                if along >= -0.01 && along <= 7.0 && rel.perp_dot(d).abs() <= 0.9 && Vec2::new(hc, hs).dot(d) >= 0.6 && !(along < 1.5 && o > id) {
                    blocker = format!(" blocked by {o:?} {:.1} m ahead at ({:.1},{:.1}) moved {:.2}", along, oc.pos.x, oc.pos.y, oc.pos.distance(oc.prev_pos));
                    break;
                }
            }
        }
        let next: Vec<String> = path.iter().skip(idx.saturating_sub(1)).take(3).map(|p| format!("({:.1},{:.1})", p.x, p.y)).collect();
        rows.push(format!(
            "  {:?} pos ({:.1},{:.1}) moved {:.2} lvl {:.1} head {:.2} idx {}/{} held {:?} waiting {:?} next {}{}",
            id,
            c.pos.x,
            c.pos.y,
            c.pos.distance(c.prev_pos),
            lvl,
            c.heading,
            idx,
            path.len(),
            rider.map(|r| (r.held, r.queue)),
            rider.and_then(|r| r.waiting),
            next.join(" "),
            blocker
        ));
    }
    rows.sort();
    if std::env::var("FULLPATH").is_ok() {
        let mut shown = 0;
        for (id, c) in w.citizens.iter() {
            if shown >= 4 || c.mode != TravelMode::Bike || c.pos.distance(at) > r {
                continue;
            }
            let Activity::Traveling { path, idx, .. } = &c.activity else { continue };
            shown += 1;
            let pts: Vec<String> = path.iter().enumerate().filter(|(_, p)| p.distance(at) < 60.0).map(|(i, p)| format!("{i}:({:.1},{:.1})L{:.1}", p.x, p.y, w.walk.level_at_node(*p))).collect();
            println!("  path of {id:?} idx {idx}: {}", pts.join(" "));
        }
    }
    println!("tick {} {:02}:{:02} riders within {r} m of ({:.0},{:.0}): {}", w.clock.tick, w.clock.hour(), w.clock.minute_of_day() % 60, at.x, at.y, rows.len());
    for r in rows {
        println!("{r}");
    }
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let src = args.get(1).cloned().expect("save path");
    let hours: u64 = args.get(2).and_then(|s| s.parse().ok()).unwrap_or(24);
    let spot: Option<Vec2> = std::env::var("SPOT").ok().and_then(|s| {
        let v: Vec<f32> = s.split(',').filter_map(|x| x.trim().parse().ok()).collect();
        (v.len() == 2).then(|| Vec2::new(v[0], v[1]))
    });
    let every: u64 = std::env::var("EVERY").ok().and_then(|s| s.parse().ok()).unwrap_or(60);
    let mut w = World::read_save(&src).expect("load");
    if let Some(v) = std::env::var("DUMP").ok() {
        let v: Vec<f32> = v.split(',').filter_map(|x| x.trim().parse().ok()).collect();
        let (at, r) = (Vec2::new(v[0], v[1]), v.get(2).copied().unwrap_or(40.0));
        for sid in w.roads.segments_near(at, r) {
            let s = w.roads.segment(sid);
            let (a, b) = w.roads.segment_points(sid);
            let (na, nb) = (w.roads.node(s.a), w.roads.node(s.b));
            println!(
                "seg {} {:?} f{} b{} hw {:.1} tunnel {} bridge {} viaduct {} ramp {} car_only {:?} a {:?} ({:.1},{:.1}) lvl {:.1} ways {} -> b {:?} ({:.1},{:.1}) lvl {:.1} ways {} | h0 {:.1} h1 {:.1} ground {:.1}/{:.1}",
                sid.0, s.kind, s.lanes_fwd, s.lanes_bwd, s.half_width(), s.tunnel, s.bridge, s.viaduct, s.ramp, s.car_only, s.a, a.x, a.y, na.level, na.segments.len(), s.b, b.x, b.y, nb.level, nb.segments.len(),
                w.road_height(sid, 0.0), w.road_height(sid, 1.0), w.ground_height(a), w.ground_height(b)
            );
        }
        for (k, f) in w.walk.footbridges.iter().enumerate() {
            if let Some(c) = w.walk.crossings.get(f.crossing as usize) {
                if c.mid.distance(at) < r {
                    println!("footbridge {k} crossing {} mid ({:.1},{:.1}) seg {} joined {:?} top {:?} foot {:?} level {}", f.crossing, c.mid.x, c.mid.y, c.segment.0, f.joined, f.top, f.foot, f.level);
                }
            }
        }
        return;
    }
    let mut minds = nd_minds::RuleBasedMind::default();
    let start = w.clock.tick;
    println!("loaded: day {} {:02}:{:02} tick {start} people {} treasury {:.0}", w.clock.day(), w.clock.hour(), w.clock.minute_of_day() % 60, w.citizens.len(), w.economy.treasury);
    let end = start + hours * 60;
    let mut still: HashMap<CitizenId, Vec2> = HashMap::new();
    let mut max_queue = 0usize;
    let mut samples = (0u64, 0u64);
    while w.clock.tick < end {
        if let Some(at) = spot {
            if (w.clock.tick - start) % every == 0 {
                spot_dump(&w, at, 25.0);
            }
            let n = w.citizens.values().filter(|c| c.mode == TravelMode::Bike && c.activity.is_traveling() && c.pos.distance(at) < 25.0 && c.pos.distance(c.prev_pos) < 0.05).count();
            max_queue = max_queue.max(n);
        }
        if w.clock.tick + 60 == end {
            still = w.citizens.iter().filter(|(_, c)| c.mode == TravelMode::Bike && c.activity.is_traveling()).map(|(id, c)| (id, c.pos)).collect();
        }
        w.tick(&mut minds);
        w.drain_events();
        if w.clock.tick % 10 == 0 {
            for c in w.citizens.values() {
                if c.mode == TravelMode::Bike && c.activity.is_traveling() {
                    samples.0 += 1;
                    if c.pos.distance(c.prev_pos) < 0.05 {
                        samples.1 += 1;
                    }
                }
            }
        }
    }
    println!("riders standing (every 10th tick over the run): {:.1}% of {} rider-samples", samples.1 as f64 * 100.0 / samples.0.max(1) as f64, samples.0);
    let stuck: Vec<CitizenId> = still.iter().filter(|(id, p)| w.citizens.get(**id).is_some_and(|c| c.activity.is_traveling() && c.mode == TravelMode::Bike && c.pos.distance(**p) < 3.0)).map(|(id, _)| *id).collect();
    let bike_bit = nd_sim::travel_log::mode_bit(nd_sim::citizens::TripMode::Bike);
    let (mut n, mut mins, mut cut) = (0u32, 0u64, 0u32);
    for (id, _) in w.citizens.iter() {
        for t in w.travel.trips(id) {
            if t.depart < start || !t.done || t.modes & bike_bit == 0 {
                continue;
            }
            if t.events & nd_sim::travel_log::ev::CUT != 0 {
                cut += 1;
                continue;
            }
            n += 1;
            mins += t.minutes as u64;
        }
    }
    let riding = w.citizens.values().filter(|c| c.mode == TravelMode::Bike && c.activity.is_traveling()).count();
    let (mut standing, mut held, mut at_stop, mut queued) = (0, 0, 0, 0);
    for (id, c) in w.citizens.iter() {
        if c.mode == TravelMode::Bike && c.activity.is_traveling() && c.pos.distance(c.prev_pos) < 0.05 {
            standing += 1;
            let r = w.peds.riders.get(&id);
            if r.is_some_and(|r| r.waiting.is_some()) {
                at_stop += 1;
            } else if r.is_some_and(|r| r.held > 0) {
                held += 1;
            } else if r.is_some_and(|r| r.queue > 0) {
                queued += 1;
            }
        }
    }
    println!("standing riders now {standing}: at a stop {at_stop}, held by a bike ahead {held}, queued behind a stop {queued}");
    println!(
        "after {hours} h: day {} {:02}:{:02} people {} treasury {:.0} bike trips done {} mean {:.1} min, cut {} | riding now {} still for the last hour {} | waiting now {} | max still near spot {}",
        w.clock.day(),
        w.clock.hour(),
        w.clock.minute_of_day() % 60,
        w.citizens.len(),
        w.economy.treasury,
        n,
        if n > 0 { mins as f64 / n as f64 } else { 0.0 },
        cut,
        riding,
        stuck.len(),
        w.peds.riders_waiting_now,
        max_queue
    );
    let mut spots: HashMap<(i32, i32), u32> = HashMap::new();
    for id in &stuck {
        let p = w.citizens[*id].pos;
        *spots.entry(((p.x / 20.0).round() as i32 * 20, (p.y / 20.0).round() as i32 * 20)).or_default() += 1;
    }
    let mut rows: Vec<_> = spots.into_iter().collect();
    rows.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
    for (s, k) in rows.iter().take(10) {
        println!("  {k} still riders at {s:?}");
    }
}
