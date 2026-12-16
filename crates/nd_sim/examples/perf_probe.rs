//! Where a big city's ticks go. Grows the demo district's layout tiled
//! 2x2 (an 8x8 grid of blocks) to a target population, saves it, and
//! measures any saved city tick by tick with the `prof!` section timers.
//!
//! cargo run --release -p nd_sim --features profile --example perf_probe -- grow 4000 city.ron
//! cargo run --release -p nd_sim --features profile --example perf_probe -- measure city.ron 1440
//!
//! [r6-perf] `measure` also takes `ND_FINGERPRINT=1` (a hash of the world
//! after the run, its lines sorted: two builds that print the same one
//! simulated the same city; `ND_DUMP=<file>` writes the RON), `ND_SLOW_MS`
//! (ticks slower than this are listed with their top sections) and
//! `ND_GUARD=1` (fail when a section is over its budget, see the end).
//! `run <city.ron> <days> [out]` runs a city on and saves it (growing big
//! cities); `people <city.ron>` times the world queries the renderer makes
//! for every figure outdoors.

use nd_minds::RuleBasedMind;
use nd_sim::roads::RoadKind;
use nd_sim::{Gesture, LandUse, PowerPlantKind, Vec2, World, WorldConfig};
use std::time::Instant;

fn big_city() -> World {
    let config = WorldConfig { max_builds_per_interval: 8, immigration_interval: 6, ..WorldConfig::default() };
    let mut world = World::new(config);
    world.drain_events();
    world.start_project();
    // [r6-perf] `ND_GRID=<n>`: n x n blocks (default 8) for bigger cities.
    let n: i32 = std::env::var("ND_GRID").ok().and_then(|v| v.parse().ok()).unwrap_or(8).max(2) / 2 * 2;
    let half = n / 2;
    let span = 140.0 * half as f32;
    for i in -half..=half {
        let c = i as f32 * 140.0;
        world.add_gesture(Gesture::Road { points: vec![Vec2::new(-span, c), Vec2::new(span, c)], lanes_fwd: 1, lanes_bwd: 1, curved: false, kind: RoadKind::Street, elevation: Vec::new(), car_only: None });
        world.add_gesture(Gesture::Road { points: vec![Vec2::new(c, -span), Vec2::new(c, span)], lanes_fwd: 1, lanes_bwd: 1, curved: false, kind: RoadKind::Street, elevation: Vec::new(), car_only: None });
    }
    let cell = |cx: f32, cy: f32| vec![Vec2::new(cx - 65.0, cy - 65.0), Vec2::new(cx + 65.0, cy - 65.0), Vec2::new(cx + 65.0, cy + 65.0), Vec2::new(cx - 65.0, cy + 65.0)];
    // The demo district's 4x4 plan, tiled.
    use LandUse::*;
    let tile = [
        [Industrial, Industrial, Residential, Residential],
        [Commercial, Entertainment, Commercial, Residential],
        [Residential, Park, Civic, Commercial],
        [Residential, Residential, Entertainment, Residential],
    ];
    for gy in 0..n as usize {
        for gx in 0..n as usize {
            let lu = tile[gy % 4][gx % 4];
            // Mostly homes outside the demo's own industrial row.
            let lu = if lu == Industrial && gy >= 4 { Residential } else { lu };
            let (x, y) = (-span + 70.0 + gx as f32 * 140.0, -span + 70.0 + gy as f32 * 140.0);
            world.add_gesture(Gesture::Zone { polygon: cell(x, y), land_use: lu });
        }
    }
    world.implement();
    world.economy.treasury = 2_000_000.0;
    world.link_to_highway(Vec2::new(0.0, span));
    for _ in 0..(3 * (n * n) as usize / 64).max(3) {
        let lot = world.lots.iter().filter(|(_, l)| l.usable() && l.land_use == LandUse::Industrial && l.building.is_none() && l.area() >= 600.0).min_by(|a, b| (a.1.area() - nd_sim::power::COAL_REFERENCE_AREA).abs().total_cmp(&(b.1.area() - nd_sim::power::COAL_REFERENCE_AREA).abs())).map(|(id, _)| id);
        if let Some(lot) = lot {
            let _ = world.build_power(lot, PowerPlantKind::Coal);
        }
    }
    world
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    // [r7-sim-thread] `ND_HYBRID=1`: the game's own mind (rules plus the
    // mock spotlight backend), so a headless run can be held against a run
    // in the game (the remote `fingerprint` command).
    let mut minds: Box<dyn nd_sim::MindProvider> = if std::env::var_os("ND_HYBRID").is_some() { Box::new(nd_minds::HybridMind::new(Box::new(nd_minds::MockBackend::default()))) } else { Box::new(RuleBasedMind::default()) };
    let minds = &mut *minds;
    match args.get(1).map(String::as_str) {
        Some("grow") => {
            let target: usize = args.get(2).and_then(|s| s.parse().ok()).unwrap_or(4000);
            let out = args.get(3).cloned().unwrap_or_else(|| "perf_city.ron".into());
            let mut w = big_city();
            let t0 = Instant::now();
            let mut settle = None;
            let max_days: u64 = std::env::var("ND_DAYS").ok().and_then(|v| v.parse().ok()).unwrap_or(60);
            for day in 0..max_days {
                for _ in 0..1440 {
                    w.tick(minds);
                    // At the target: no more newcomers, and a day to settle in.
                    if settle.is_none() && w.citizens.len() >= target {
                        w.config.immigration_interval = u64::MAX / 4;
                        settle = Some(day + 1);
                    }
                }
                w.economy.treasury = w.economy.treasury.max(1_000_000.0);
                let _ = nd_sim::prof::take();
                println!("day {:>2}: pop {:>5} buildings {:>4} cars {:>4} ({:.0} s)", day + 1, w.citizens.len(), w.buildings.len(), w.traffic.cars.len(), t0.elapsed().as_secs_f64());
                if settle.is_some_and(|d| day >= d) {
                    break;
                }
                if (day + 1) % 5 == 0 {
                    w.write_ron_gz(std::io::BufWriter::new(std::fs::File::create(&out).expect("create"))).expect("save");
                }
            }
            w.write_ron_gz(std::io::BufWriter::new(std::fs::File::create(&out).expect("create"))).expect("save");
            println!("saved {out}");
        }
        Some("measure") => {
            let path = args.get(2).expect("save path");
            let ticks: u64 = args.get(3).and_then(|s| s.parse().ok()).unwrap_or(1440);
            let mut w = World::read_save(path).expect("load");
            println!("pop {} buildings {} cars {} walk nodes {} tow jobs {}", w.citizens.len(), w.buildings.len(), w.traffic.cars.len(), w.walk.nodes.len(), w.enforcement.jobs.len());
            let _ = nd_sim::prof::take();
            nd_sim::work::enable(true);
            let mut times: Vec<f64> = Vec::new();
            // [r6-perf] Each tick's sections, added up here, so a slow tick
            // can say where it went.
            let mut table: std::collections::BTreeMap<&'static str, nd_sim::prof::Entry> = Default::default();
            let mut events: std::collections::BTreeMap<String, u64> = Default::default();
            let slow_ms: f64 = std::env::var("ND_SLOW_MS").ok().and_then(|s| s.parse().ok()).unwrap_or(100.0);
            // [r19-midnight] `ND_SLOW_TOP=n`: how many sections a slow tick lists (5).
            let slow_top: usize = std::env::var("ND_SLOW_TOP").ok().and_then(|s| s.parse().ok()).unwrap_or(5);
            for _ in 0..ticks {
                let t = Instant::now();
                w.tick(minds);
                let dt = t.elapsed().as_secs_f64() * 1000.0;
                let this = nd_sim::prof::take();
                // [r6-perf] What the renderer is told each tick.
                for e in w.drain_events() {
                    let name = format!("{e:?}");
                    *events.entry(name.split(['(', ' ', '{']).next().unwrap_or("").to_string()).or_insert(0u64) += 1;
                }
                // [saves] The ticks a player would feel as a hitch.
                if dt > slow_ms {
                    let mut top: Vec<_> = this.iter().map(|(n, e)| (*n, e.total * 1000.0)).collect();
                    top.sort_by(|a, b| b.1.total_cmp(&a.1));
                    let top: Vec<String> = top.iter().take(slow_top).map(|(n, ms)| format!("{n} {ms:.0}")).collect();
                    println!("slow tick {} (day {} {}): {dt:.0} ms: {}", w.clock.tick, w.clock.day() + 1, w.clock.format_hhmm(), top.join(", "));
                }
                for (n, e) in this {
                    let t = table.entry(n).or_default();
                    t.calls += e.calls;
                    t.total += e.total;
                    t.max = t.max.max(e.max);
                }
                times.push(dt);
            }
            // [r6-perf] What the run left behind: two builds that print the
            // same fingerprint simulated the same city.
            if std::env::var_os("ND_FINGERPRINT").is_some() {
                let (h, len) = w.fingerprint().expect("save");
                if let Some(dump) = std::env::var_os("ND_DUMP") {
                    std::fs::write(dump, w.to_ron().expect("save")).expect("dump");
                }
                println!("fingerprint {h:016x} ({len} bytes) tick {} treasury {:.2} pop {} cars {}", w.clock.tick, w.economy.treasury, w.citizens.len(), w.traffic.cars.len());
            }
            let total: f64 = times.iter().sum();
            let mut sorted = times.clone();
            sorted.sort_by(f64::total_cmp);
            let pct = |q: f64| sorted[((sorted.len() - 1) as f64 * q) as usize];
            println!("ticks {ticks}: mean {:.2} ms, p50 {:.2}, p95 {:.2}, p99 {:.2}, max {:.2} ms; pop now {}", total / ticks as f64, pct(0.5), pct(0.95), pct(0.99), pct(1.0), w.citizens.len());
            println!("events: {events:?}");
            println!("parks found full {} | bench meetings {} | cyclists ran reds {}", w.seats.full_total, w.seats.met_total, w.peds.red_lights_run_total);
            // [r19-midnight] The night's back-lot buying (alley trials).
            let ms = &w.vehicles.market.stats;
            println!("alleys cut {} refused {} | car parks bought {}", ms.alleys_total, ms.alleys_refused_total, ms.back_lots_total);
            let mut rows: Vec<_> = table.into_iter().collect();
            rows.sort_by(|a, b| b.1.total.total_cmp(&a.1.total));
            println!("{:<26} {:>8} {:>10} {:>10} {:>9}", "section", "calls", "total ms", "ms/tick", "max ms");
            for (name, e) in rows.iter().take(250) {
                println!("{:<26} {:>8} {:>10.1} {:>10.3} {:>9.2}", name, e.calls, e.total * 1000.0, e.total * 1000.0 / ticks as f64, e.max * 1000.0);
            }
            // [r32-play] The work the hot passes did (`nd_sim::work`), per tick.
            for (name, n) in nd_sim::work::take() {
                println!("work {name:<24} {n:>12} ({:.1} a tick)", n as f64 / ticks as f64);
            }
            // [r6-perf] The regression guard: `ND_GUARD=1` checks the run
            // against budgets (ms a tick for a section, `tick` for the mean
            // tick, `max` for the slowest), the defaults below or
            // `ND_BUDGET=section=ms,...`, and fails when one blows up. The
            // defaults are about three times what Harvey's day-65 city
            // (15,000 people) takes after r6-perf, so only a real blow-up
            // (an O(n^2) scan, a search gone wide) trips them.
            if std::env::var_os("ND_GUARD").is_some() {
                let mut budget: Vec<(String, f64)> = [("tick", 100.0), ("max", 600.0), ("step_citizens", 60.0), ("step_traffic", 30.0), ("walk_astar", 6.0), ("tr_lane_changes", 12.0), ("hourly_society", 5.0), ("step_tow_jobs", 3.0), ("lane_search", 10.0)].iter().map(|(k, v)| (k.to_string(), *v)).collect();
                if let Ok(spec) = std::env::var("ND_BUDGET") {
                    for kv in spec.split(',').filter(|s| !s.is_empty()) {
                        let Some((k, v)) = kv.split_once('=') else { continue };
                        let Ok(v) = v.trim().parse::<f64>() else { continue };
                        budget.retain(|(n, _)| n != k.trim());
                        budget.push((k.trim().to_string(), v));
                    }
                }
                let mut over = Vec::new();
                for (name, limit) in &budget {
                    let got = match name.as_str() {
                        "tick" => total / ticks as f64,
                        "max" => pct(1.0),
                        n => rows.iter().find(|(r, _)| *r == n).map_or(0.0, |(_, e)| e.total * 1000.0 / ticks as f64),
                    };
                    if got > *limit {
                        over.push(format!("{name} {got:.2} ms over its {limit} ms"));
                    }
                }
                if over.is_empty() {
                    println!("guard: every section within budget");
                } else {
                    for o in &over {
                        println!("OVER BUDGET: {o}");
                    }
                    std::process::exit(2);
                }
            }
        }
        // [r38-load] How late people start work: the minutes after their
        // shift opened that each was first at it, over a day, by quarters of
        // the citizens in id order (who decides first in a tick).
        Some("shifts") => {
            let mut w = World::read_save(args.get(2).expect("save path")).expect("load");
            nd_sim::work::enable(true);
            let mut first: std::collections::BTreeMap<nd_sim::CitizenId, (u8, u64)> = Default::default();
            let mut due: std::collections::BTreeMap<nd_sim::CitizenId, u8> = Default::default();
            // Minutes each spent put off by the cap on trips a tick.
            let mut waited: std::collections::BTreeMap<nd_sim::CitizenId, u64> = Default::default();
            let mut capped = 0;
            let mut put_off = 0;
            for _ in 0..1440 {
                w.tick(minds);
                w.drain_events();
                let n = nd_sim::work::take().get("trips_put_off").copied().unwrap_or(0);
                capped += (n > 0) as u32;
                put_off += n;
                let now = w.clock.minute_of_day();
                for (id, c) in w.citizens.iter() {
                    if n > 0 && c.next_decision_tick == w.clock.tick + 1 && !c.activity.is_traveling() {
                        *waited.entry(id).or_default() += 1;
                    }
                    let Some(s) = w.work_shift(c).filter(|s| !s.always()) else { continue };
                    if now == s.open as u64 * 60 {
                        due.insert(id, s.open);
                    }
                    if due.get(&id) == Some(&s.open) && !first.contains_key(&id) && matches!(c.activity, nd_sim::Activity::Working) {
                        first.insert(id, (s.open, (now + 1440 - s.open as u64 * 60) % 1440));
                    }
                }
            }
            println!("ticks at the cap {capped}, decisions put off {put_off}");
            let order: Vec<nd_sim::CitizenId> = w.citizens.keys().filter(|id| due.contains_key(id)).collect();
            for (q, ids) in order.chunks(order.len().div_ceil(4).max(1)).enumerate() {
                let mut late: Vec<u64> = ids.iter().filter_map(|id| first.get(id).map(|f| f.1)).collect();
                late.sort_unstable();
                let at = |p: f64| late.get(((late.len().max(1) - 1) as f64 * p) as usize).copied().unwrap_or(0);
                let mut waits: Vec<u64> = ids.iter().map(|id| waited.get(id).copied().unwrap_or(0)).collect();
                waits.sort_unstable();
                println!("quarter {}: put off {:.1} minutes a day on average, p90 {}", q + 1, waits.iter().sum::<u64>() as f64 / waits.len().max(1) as f64, waits[(waits.len() - 1) * 9 / 10]);
                println!("quarter {}: {} due, {} came; minutes late mean {:.1}, p50 {}, p90 {}, p99 {}; over 30 min {}", q + 1, ids.len(), late.len(), late.iter().sum::<u64>() as f64 / late.len().max(1) as f64, at(0.5), at(0.9), at(0.99), late.iter().filter(|m| **m > 30).count());
            }
        }
        // [r6-perf] Run a saved city on for some days (a row a day) and
        // save it: big cities for `measure`. `ND_FAST_IMMIGRATION=1` lets
        // newcomers in every tick, `ND_TREASURY` keeps the city solvent.
        Some("run") => {
            let path = args.get(2).expect("save path");
            let days: u64 = args.get(3).and_then(|s| s.parse().ok()).unwrap_or(1);
            let out = args.get(4).cloned();
            let mut w = World::read_save(path).expect("load");
            if std::env::var_os("ND_FAST_IMMIGRATION").is_some() {
                w.config.immigration_interval = 1;
                w.config.max_builds_per_interval = w.config.max_builds_per_interval.max(16);
            }
            let floor: Option<f64> = std::env::var("ND_TREASURY").ok().and_then(|s| s.parse().ok());
            let t0 = Instant::now();
            for day in 0..days {
                let t = Instant::now();
                for _ in 0..1440 {
                    w.tick(minds);
                }
                if let Some(f) = floor {
                    w.economy.treasury = w.economy.treasury.max(f as _);
                }
                let _ = nd_sim::prof::take();
                println!("day {:>3}: pop {:>6} buildings {:>5} cars {:>5} walk nodes {:>6} | {:.1} s ({:.0} s in all)", day + 1, w.citizens.len(), w.buildings.len(), w.traffic.cars.len(), w.walk.nodes.len(), t.elapsed().as_secs_f64(), t0.elapsed().as_secs_f64());
                if let Some(out) = &out {
                    if (day + 1) % 5 == 0 || day + 1 == days {
                        let f = std::io::BufWriter::new(std::fs::File::create(out).expect("create"));
                        w.write_ron_gz(f).expect("save");
                    }
                }
            }
        }
        // [r19-midnight] `snap <city.ron> <ticks> <out.ron>`: run on a few
        // ticks and save (a city just before midnight, for quick reruns).
        Some("snap") => {
            let path = args.get(2).expect("save path");
            let ticks: u64 = args.get(3).and_then(|s| s.parse().ok()).unwrap_or(1);
            let out = args.get(4).expect("out path");
            let mut w = World::read_save(path).expect("load");
            for _ in 0..ticks {
                w.tick(minds);
            }
            let f = std::io::BufWriter::new(std::fs::File::create(out).expect("create"));
            w.write_ron_gz(f).expect("save");
            println!("saved {out} at day {} {}", w.clock.day() + 1, w.clock.format_hhmm());
        }
        // [r28-saves] `livecheck <city.ron> <ticks> [dump dir]`: play a city
        // on with this build, then load what it would save at today's
        // version and again as each older version (so the migrations from
        // there on run) and laid by no rules. A migration that changes such
        // a save is a repair play still needs, not a one-time fix-up.
        Some("livecheck") => {
            let path = args.get(2).expect("save path");
            let ticks: u64 = args.get(3).and_then(|s| s.parse().ok()).unwrap_or(1440);
            let dump = args.get(4).cloned();
            let mut w = World::read_save(path).expect("load");
            for _ in 0..ticks {
                w.tick(minds);
            }
            let latest = w.version;
            let load_as = |version: u32, laid_by: u32| {
                let mut copy = w.exact_copy();
                copy.version = version;
                copy.laid_by = laid_by;
                let t = Instant::now();
                let loaded = World::from_ron(&copy.to_ron().expect("save")).expect("load");
                (loaded.fingerprint().expect("fp").0, t.elapsed().as_secs_f64(), loaded)
            };
            let (now, secs, now_w) = load_as(latest, w.laid_by);
            println!("played {ticks} ticks; saved as version {latest} laid_by {}: fingerprint {now:016x} (load {secs:.1} s)", w.laid_by);
            if let Some(d) = &dump {
                std::fs::write(format!("{d}/live_now.ron"), now_w.to_ron().expect("ron")).expect("dump");
            }
            let mut prev = now;
            for v in (1..latest).rev() {
                let (h, secs, lw) = load_as(v, w.laid_by);
                let names: Vec<&str> = lw.load_report.as_ref().map(|r| r.migrations.clone()).unwrap_or_default();
                println!("as version {v:>2}: {h:016x} {} ({} migration(s), newest '{}', load {secs:.1} s)", if h == prev { "same" } else { "CHANGED" }, names.len(), names.first().copied().unwrap_or(""));
                if h != prev {
                    if let Some(d) = &dump {
                        std::fs::write(format!("{d}/live_v{v}.ron"), lw.to_ron().expect("ron")).expect("dump");
                    }
                }
                prev = h;
            }
            let (h, _, _) = load_as(1, 0);
            println!("as version 1, laid by no rules: {h:016x} {}", if h == prev { "same as version 1" } else { "CHANGED by the relay" });
            println!("RESULT {}", if h == now { "a save of this build loads the same with every migration run again" } else { "DIFFERS" });
        }
        // [r28-saves] `dryrun <city.ron>`: what laying the city's roads again
        // by today's rules would demolish (`World::relay_dry_run`).
        Some("dryrun") => {
            let path = args.get(2).expect("save path");
            let w = World::read_save(path).expect("load");
            // [r30-roads] A save laid by older rules was laid again on this
            // load: what that did.
            if let Some(r) = w.load_report.as_ref().and_then(|l| l.relay.as_ref()) {
                println!("on load: {}", r.line());
                for (id, name, at) in &r.demolished {
                    println!("  demolished on load {id:?} {name} at ({:.0}, {:.0})", at.x, at.y);
                }
            }
            let t = Instant::now();
            let r = w.relay_dry_run();
            println!("{} ({:.1} s)", r.line(), t.elapsed().as_secs_f64());
            for (id, name, at) in &r.demolished {
                println!("  would demolish {id:?} {name} at ({:.0}, {:.0})", at.x, at.y);
            }
        }
        // [r6-perf] What drawing the people costs per frame: each world
        // query the renderer's `sync_citizens` makes, over everyone outdoors.
        Some("people") => {
            let path = args.get(2).expect("save path");
            let w = World::read_save(path).expect("load");
            let shown: Vec<_> = w.citizens.iter().filter(|(_, c)| c.is_visible()).map(|(id, _)| id).collect();
            println!("{} citizens shown of {}", shown.len(), w.citizens.len());
            let down = w.down_on_street();
            let time = |name: &str, f: &dyn Fn(nd_sim::CitizenId) -> f32| {
                let t = Instant::now();
                let mut acc = 0.0;
                for _ in 0..5 {
                    for &id in &shown {
                        acc += f(id);
                    }
                }
                println!("{name:<24} {:>8.2} ms a frame ({acc:.0})", t.elapsed().as_secs_f64() * 1000.0 / 5.0);
            };
            time("pose_with", &|id| w.pose_with(id, &down) as u8 as f32);
            time("citizen_in_tunnel", &|id| w.citizen_in_tunnel(&w.citizens[id]) as u8 as f32);
            time("walker_way_height", &|id| w.walker_way_height(&w.citizens[id], w.citizens[id].pos).unwrap_or(0.0));
            time("ground_height", &|id| w.ground_height(w.citizens[id].pos));
            time("is_water", &|id| w.landscape.is_water(w.citizens[id].pos) as u8 as f32);
            time("walker_level", &|id| w.walker_level(&w.citizens[id], w.citizens[id].pos));
            time("wheeling_bike", &|id| w.wheeling_bike(&w.citizens[id]) as u8 as f32);
            time("on_platform", &|id| w.citizens[id].on_platform() as u8 as f32);
            time("leg_is_plain", &|id| match &w.citizens[id].activity {
                nd_sim::Activity::Traveling { path, idx, .. } if *idx > 0 && *idx < path.len() => w.leg_is_plain(path[*idx - 1], path[*idx], 40.0) as u8 as f32,
                _ => 0.0,
            });
            let traveling = shown.iter().filter(|&&id| matches!(&w.citizens[id].activity, nd_sim::Activity::Traveling { path, idx, .. } if *idx > 0 && *idx < path.len())).count();
            println!("{traveling} of them on a leg");
        }
        _ => eprintln!("perf_probe grow <population> <out.ron> | measure <city.ron> <ticks> | run <city.ron> <days> [out.ron]"),
    }
}
