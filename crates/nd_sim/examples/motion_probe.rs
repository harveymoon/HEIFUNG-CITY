//! [r18-motion] Record how bikes move through a spot, tick by tick and
//! frame by frame, for `tools/motion/draw_motion.py` to draw.
//!
//! Loads a save, runs `WARM` ticks, then records `TICKS` ticks of every
//! rider within `R` metres of `SPOT`: the sim point and heading each tick,
//! why it stands (a stop, held by a bike, queued), and the pose the
//! renderer draws at `FRAMES` frames through each tick (the very function
//! the game draws with, `nd_sim::rider_pose`, with the standing spread).
//! Riders who appear or vanish inside the circle are noted (pop-in/out).
//! Writes one JSON file: the streets and crossings round the spot and the
//! ticks.
//!
//! SPOT=-445,381 R=35 WARM=0 TICKS=40 FRAMES=15 OUT=motion.json \
//!   cargo run --profile fast -p nd_sim --example motion_probe -- save.ron
//!
//! `AT=hh:mm` runs on to that time of day first (after `WARM`).
//! `SAVE_AT=path` writes the world after the warm-up (to start again there).

use nd_sim::citizens::TravelMode;
use nd_sim::rider_pose::{drawn_at, ease_spread, feet_height, lane_offset, DrawnAt};
use std::collections::HashMap;
use nd_sim::{Activity, Vec2, World};
use std::fmt::Write as _;

fn env_f(k: &str, d: f32) -> f32 {
    std::env::var(k).ok().and_then(|s| s.parse().ok()).unwrap_or(d)
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let src = args.get(1).cloned().expect("save path");
    let spot: Vec2 = std::env::var("SPOT")
        .ok()
        .and_then(|s| {
            let v: Vec<f32> = s.split(',').filter_map(|x| x.trim().parse().ok()).collect();
            (v.len() == 2).then(|| Vec2::new(v[0], v[1]))
        })
        .expect("SPOT=x,y");
    let r = env_f("R", 35.0);
    let warm = env_f("WARM", 0.0) as u64;
    let ticks = env_f("TICKS", 40.0) as u64;
    let frames = env_f("FRAMES", 15.0).max(1.0) as usize;
    let out = std::env::var("OUT").unwrap_or_else(|_| "motion.json".into());
    let mut w = World::read_save(&src).expect("load");
    let mut minds = nd_minds::RuleBasedMind::default();
    for _ in 0..warm {
        w.tick(&mut minds);
        w.drain_events();
    }
    if let Ok(at) = std::env::var("AT") {
        let v: Vec<u64> = at.split(':').filter_map(|x| x.parse().ok()).collect();
        let want = v[0] * 60 + v.get(1).copied().unwrap_or(0);
        let mut guard = 0;
        while (w.clock.minute_of_day() as u64) != want && guard < 2000 {
            w.tick(&mut minds);
            w.drain_events();
            guard += 1;
        }
    }
    if let Ok(p) = std::env::var("SAVE_AT") {
        w.write_ron(std::io::BufWriter::new(std::fs::File::create(&p).expect("create"))).expect("save");
    }
    let mut js = String::new();
    let _ = write!(js, "{{\"spot\":[{},{}],\"r\":{},\"frames\":{},\"start_tick\":{},\"time\":\"{:02}:{:02}\",\"day\":{},", spot.x, spot.y, r, frames, w.clock.tick, w.clock.hour(), w.clock.minute_of_day() % 60, w.clock.day());
    // The streets and crossings round the spot.
    js.push_str("\"segments\":[");
    let mut first = true;
    for sid in w.roads.segments_near(spot, r + 40.0) {
        let s = w.roads.segment(sid);
        let (a, b) = w.roads.segment_points(sid);
        let lvl = (w.roads.node(s.a).level + w.roads.node(s.b).level) as f32 * 0.5;
        if !first {
            js.push(',');
        }
        first = false;
        let _ = write!(js, "{{\"id\":{},\"a\":[{:.2},{:.2}],\"b\":[{:.2},{:.2}],\"hw\":{:.2},\"lvl\":{:.1},\"fwd\":{},\"bwd\":{},\"kind\":\"{:?}\"}}", sid.0, a.x, a.y, b.x, b.y, s.half_width(), lvl, s.lanes_fwd, s.lanes_bwd, s.kind);
    }
    js.push_str("],\"crossings\":[");
    first = true;
    for (k, c) in w.walk.crossings.iter().enumerate() {
        if c.mid.distance(spot) > r + 30.0 {
            continue;
        }
        let (a, b) = (w.walk.nodes[c.a as usize].pos, w.walk.nodes[c.b as usize].pos);
        let sig = w.peds.crossings.get(k).and_then(|i| i.signal).is_some();
        if !first {
            js.push(',');
        }
        first = false;
        let _ = write!(js, "{{\"k\":{k},\"a\":[{:.2},{:.2}],\"b\":[{:.2},{:.2}],\"signal\":{sig},\"kind\":\"{:?}\"}}", a.x, a.y, b.x, b.y, c.kind);
    }
    js.push_str("],\"ticks\":[");
    let mut prev_ids: Vec<nd_sim::CitizenId> = Vec::new();
    // The spread each rider is drawn with, eased as the game does.
    let mut spreads: HashMap<nd_sim::CitizenId, (Vec2, f64)> = HashMap::new();
    let secs = w.config.traffic_seconds_per_tick as f64;
    for t in 0..ticks {
        w.tick(&mut minds);
        w.drain_events();
        if t > 0 {
            js.push(',');
        }
        let _ = write!(js, "{{\"tick\":{},\"time\":\"{:02}:{:02}\",\"riders\":[", w.clock.tick, w.clock.hour(), w.clock.minute_of_day() % 60);
        let mut ids = Vec::new();
        let mut firstr = true;
        for (id, c) in w.citizens.iter() {
            let near = c.pos.distance(spot) <= r || c.prev_pos.distance(spot) <= r;
            let was = prev_ids.contains(&id);
            let riding = c.mode == TravelMode::Bike && c.activity.is_traveling();
            if !(near && riding) && !was {
                continue;
            }
            if near && riding {
                ids.push(id);
            }
            let key = format!("{:?}", id).replace("CitizenId(", "").replace(')', "");
            if !firstr {
                js.push(',');
            }
            firstr = false;
            let visible = c.is_visible() && riding;
            let act = match &c.activity {
                Activity::Traveling { .. } => "travel",
                Activity::Idle => "idle",
                Activity::Sitting { .. } => "sit",
                Activity::Waiting { .. } => "wait",
                _ => "other",
            };
            let rider = w.peds.riders.get(&id);
            let lvl = w.walker_level(c, c.pos);
            let wheel = w.wheeling_bike(c);
            let (idx, plen) = match &c.activity {
                Activity::Traveling { path, idx, .. } => (*idx, path.len()),
                _ => (0, 0),
            };
            let (wait_cr, wait_since) = rider.and_then(|r| r.waiting).map_or((-1i64, 0u64), |(k, s)| (k as i64, s));
            let _ = write!(
                js,
                "{{\"id\":\"{key}\",\"mode\":\"{:?}\",\"act\":\"{act}\",\"vis\":{visible},\"x\":{:.3},\"y\":{:.3},\"px\":{:.3},\"py\":{:.3},\"h\":{:.4},\"ph\":{:.4},\"lvl\":{:.2},\"wheel\":{wheel},\"idx\":{idx},\"plen\":{plen},\"held\":{},\"queue\":{},\"wait\":{wait_cr},\"wait_for\":{},\"by\":\"{}\",\"frames\":[",
                c.mode,
                c.pos.x,
                c.pos.y,
                c.prev_pos.x,
                c.prev_pos.y,
                c.heading,
                c.prev_heading,
                lvl,
                rider.map_or(0, |r| r.held),
                rider.map_or(0, |r| r.queue),
                if wait_cr >= 0 { w.clock.tick - wait_since } else { 0 },
                w.peds.held_by.get(&id).map_or(String::new(), |o| format!("{:?}", o).replace("CitizenId(", "").replace(')', "")),
            );
            if visible {
                for k in 1..=frames {
                    let f = k as f32 / frames as f32;
                    let DrawnAt { pos: p, heading: h, leg } = drawn_at(c, f);
                    let p = if !wheel {
                        let target = lane_offset(&w, id, h);
                        let now = (w.clock.tick as f64 + f as f64) * secs;
                        let (cur, at) = spreads.get(&id).copied().unwrap_or((target, 0.0));
                        let next = if at <= 0.0 || now - at > 60.0 { target } else { ease_spread(cur, target, (now - at) as f32) };
                        spreads.insert(id, (next, now));
                        p + next
                    } else {
                        p
                    };
                    let z = feet_height(&w, c, &DrawnAt { pos: p, heading: h, leg });
                    if k > 1 {
                        js.push(',');
                    }
                    let _ = write!(js, "[{:.3},{:.3},{:.4},{:.2}]", p.x, p.y, h, z);
                }
            }
            js.push_str("]}");
        }
        js.push_str("]}");
        prev_ids = ids;
    }
    js.push_str("]}");
    std::fs::write(&out, js).expect("write");
    println!("wrote {out}: {ticks} ticks from {:02}:{:02}", w.clock.hour(), w.clock.minute_of_day() % 60);
}
