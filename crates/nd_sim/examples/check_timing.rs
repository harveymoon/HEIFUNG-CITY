//! Time the editing actions on a loaded save: the project check of a road
//! drawn (the trial rebuild), what implementing it costs, an Edit drag, a
//! zoning brush stroke and a district brush stroke. Not part of the game.
//!
//! `check_timing <save> [roads] [drags]` (defaults 3 and 1): the roads are
//! picked from the city itself (a short street off the middle of a built
//! street piece, at right angles), each on a fresh copy of the loaded city.
//! With `--features profile` every action also lists the sections it ran
//! (`prof!`): how many World clones (`check.clone`), road layings
//! (`rb.lay_roads`, `impl.mend_curves`) and rebuilds (`rebuild`) it took,
//! and what else ran on the road change. `ND_FP=1` prints the fingerprint
//! of the world after each implement (the same before and after a
//! refactor: the same city). With `ND_KINDS=1` too, after each kind's
//! implement and an hour of play on it (the state no save holds, the lanes
//! and the walk graph, shows in what the hour does). `ND_REPS=n` makes
//! every kind's edit n times on fresh copies and prints the median and the
//! spread ([r38-edit]).
use nd_sim::plan::Gesture;
use nd_sim::roads::RoadKind;
use nd_sim::{LandUse, Vec2, World};
use std::time::Instant;

fn sections(what: &str) {
    #[cfg(feature = "profile")]
    {
        let mut rows: Vec<_> = nd_sim::prof::take().into_iter().filter(|(_, e)| e.total > 0.002 || matches!(e.calls, 1..=9)).collect();
        rows.sort_by(|a, b| b.1.total.total_cmp(&a.1.total));
        let list: Vec<String> = rows.iter().take(if std::env::var_os("ND_ALL").is_some() { 200 } else { 40 }).map(|(n, e)| format!("{n} x{} {:.0}ms", e.calls, e.total * 1000.0)).collect();
        if !what.is_empty() {
            println!("    [{what}] {}", list.join(", "));
        }
    }
    #[cfg(not(feature = "profile"))]
    let _ = what;
}

fn ms(t: Instant) -> f64 {
    t.elapsed().as_secs_f64() * 1000.0
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    // [r33-edit] `ND_FULL=1`: rebuild everything that follows the roads
    // whole, as before the incremental rebuilds (to time against).
    if std::env::var_os("ND_FULL").is_some() {
        nd_sim::roads::set_full_rebuild(true);
    }
    let t = Instant::now();
    let loaded = World::read_save(&args[1]).expect("load");
    let roads: usize = args.get(2).and_then(|s| s.parse().ok()).unwrap_or(3);
    let drags: usize = args.get(3).and_then(|s| s.parse().ok()).unwrap_or(1);
    let fp = std::env::var_os("ND_FP").is_some();
    println!("load {:.2}s: {} people, {} buildings, {} lots, {} road pieces", t.elapsed().as_secs_f32(), loaded.citizens.len(), loaded.buildings.len(), loaded.lots.len(), loaded.roads.alive_segments().count());
    sections("");
    let t = Instant::now();
    let copy = loaded.clone();
    println!("one World clone {:.0} ms", ms(t));
    drop(copy);
    let t = Instant::now();
    let copy = loaded.exact_copy();
    println!("one World exact_copy {:.0} ms", ms(t));
    drop(copy);
    sections("");

    // Streets to draw from: built street pieces long enough to branch off.
    let streets: Vec<(Vec2, Vec2)> = loaded
        .roads
        .alive_segments()
        .filter(|(_, s)| s.kind == RoadKind::Street && s.car_only != Some(true) && s.lanes_fwd + s.lanes_bwd >= 2)
        .map(|(_, s)| (loaded.roads.node(s.a).pos, loaded.roads.node(s.b).pos))
        .filter(|(a, b)| a.distance(*b) > 60.0)
        .collect();
    let step = (streets.len() / roads.max(1)).max(1);
    for (k, (a, b)) in streets.iter().step_by(step).take(roads).enumerate() {
        let mid = a.lerp(*b, 0.5);
        let dir = (*b - *a).normalize_or_zero();
        let side = Vec2::new(-dir.y, dir.x);
        let (p, q) = (mid, mid + side * 90.0);
        let mut w = loaded.exact_copy();
        sections("");
        // Enter on the Road tool: the gesture, then the plan view's check.
        let t = Instant::now();
        w.add_gesture(Gesture::Road { points: vec![p, q], lanes_fwd: 1, lanes_bwd: 1, curved: false, kind: RoadKind::Street, elevation: Vec::new(), car_only: None });
        let add = ms(t);
        let t = Instant::now();
        let check = w.active_project_check();
        let first = ms(t);
        sections("check");
        // The demolition guard's plan impact before implementing.
        let t = Instant::now();
        let impact = w.plan_impact(&check);
        let guard = ms(t);
        sections("impact");
        // [r32-edit] Walkers sent on by the reroute, and as many as judging
        // every walker sends on (before the changed area).
        let full_sent = {
            let mut f = w.clone();
            World::probe_full_reroute(true);
            let before = f.peds.closed_way_reroutes_total;
            let _ = f.try_implement();
            World::probe_full_reroute(false);
            f.peds.closed_way_reroutes_total - before
        };
        sections("");
        let sent0 = w.peds.closed_way_reroutes_total;
        let t = Instant::now();
        let ok = w.try_implement();
        let imp = ms(t);
        sections("implement");
        println!("  walkers sent on: {} (judging everyone: {full_sent}); road diff: {} added, {} removed, {} reshaped, {} cells", w.peds.closed_way_reroutes_total - sent0, w.roads.changed.added.len(), w.roads.changed.removed.len(), w.roads.changed.reshaped.len(), w.roads.changed.cell_count());
        println!(
            "road {k} ({:.0},{:.0})->({:.0},{:.0}): add {add:.0} ms, check {first:.0} ms, impact {guard:.0} ms, implement {imp:.0} ms; lost {} refusal {:?} ok {}",
            p.x,
            p.y,
            q.x,
            q.y,
            impact.lost.len(),
            check.refusal.map(|s| s.chars().take(60).collect::<String>()),
            ok.is_ok()
        );
        // [r28-plancheck] What the next ticks pay for the road change
        // (lanes, walks, closed ways, conflicts, ETAs rebuilt on demand),
        // against the same ticks of the city as loaded.
        if k == 0 {
            let mut mind = nd_minds::RuleBasedMind::default();
            let mut plain = loaded.clone();
            sections("");
            for (label, city) in [("after the road", &mut w), ("as loaded", &mut plain)] {
                let t = Instant::now();
                for _ in 0..2 {
                    city.tick(&mut mind);
                }
                println!("  two ticks {label}: {:.0} ms", ms(t));
                sections(label);
            }
            drop(plain);
        }
        if fp {
            let (h, len) = w.fingerprint().expect("fingerprint");
            println!("  fingerprint after implement {h:016x} ({len} bytes) buildings {} lots {} treasury {:.2}", w.buildings.len(), w.lots.len(), w.economy.treasury);
        }
    }

    // An Edit drag: the end of a built street moved a metre a frame.
    let ids: Vec<_> = loaded.master.gestures.iter().filter(|(_, g)| matches!(g, Gesture::Road { kind: RoadKind::Street, points, .. } if points.len() >= 2)).map(|(id, _)| *id).collect();
    for (k, id) in ids.iter().step_by((ids.len() / drags.max(1)).max(1)).take(drags).enumerate() {
        let mut w = loaded.exact_copy();
        let g0 = w.master.gestures[id].clone();
        let n = g0.points().len();
        let mut frames = Vec::new();
        for f in 1..=6 {
            let mut g = g0.clone();
            let at = g.points()[n - 1] + Vec2::new(f as f32, 0.0);
            g.move_point(n - 1, at);
            let t = Instant::now();
            w.set_gesture(*id, g, f == 1);
            // What the plan view did on every frame of the drag.
            let _ = w.active_project_check();
            frames.push(ms(t));
        }
        sections("drag");
        println!("edit drag {k} (gesture {}): per frame {:?} ms", id.0, frames.iter().map(|x| x.round()).collect::<Vec<_>>());
    }

    // [r32-edit] One edit of each kind, each on a fresh copy of the city:
    // Enter (the trial check) and implement, with the implement's steps.
    if std::env::var_os("ND_KINDS").is_some() {
        let pick = |k: usize| streets[(streets.len() * (2 * k + 1) / 11).min(streets.len() - 1)];
        let road_ids: Vec<_> = loaded.master.gestures.iter().filter(|(_, g)| matches!(g, Gesture::Road { kind: RoadKind::Street, points, .. } if points.len() == 2)).map(|(id, _)| *id).collect();
        const KINDS: [&str; 6] = ["street", "dead end", "roundabout", "bulldoze", "zoning", "junction move"];
        let only = std::env::var("ND_KIND").ok();
        // Every kind in turn, then all again: the parcel cut remembers its
        // last few answers, so the same edit twice running would time a
        // repeated Enter, not the first one a player waits for.
        let reps: usize = std::env::var("ND_REPS").ok().and_then(|s| s.parse().ok()).unwrap_or(1).max(1);
        let mut times: std::collections::BTreeMap<(usize, usize), Vec<(f64, f64)>> = Default::default();
        for rep in 0..reps {
        for (ki, kind) in KINDS.into_iter().enumerate() {
            if only.as_deref().is_some_and(|o| o != kind) {
                continue;
            }
            for k in 0..2 {
                let (a, b) = pick((k + 2 * KINDS.iter().position(|x| *x == kind).unwrap_or(0)) % 10);
                let mid = a.lerp(b, 0.5);
                let dir = (b - a).normalize_or_zero();
                let side = Vec2::new(-dir.y, dir.x);
                let mut w = loaded.exact_copy();
                let road = |pts: Vec<Vec2>| Gesture::Road { points: pts, lanes_fwd: 1, lanes_bwd: 1, curved: false, kind: RoadKind::Street, elevation: Vec::new(), car_only: None };
                match kind {
                    "street" => {
                        w.add_gesture(road(vec![mid, mid + side * 120.0, mid + side * 120.0 + dir * 80.0]));
                    }
                    "dead end" => {
                        w.add_gesture(road(vec![mid, mid - side * 40.0]));
                    }
                    "roundabout" => {
                        let _ = w.add_roundabout(mid, 20.0, 1);
                    }
                    "bulldoze" => {
                        let id = road_ids[(road_ids.len() * (3 * k + 1) / 7).min(road_ids.len() - 1)];
                        w.remove_gesture(id);
                    }
                    "junction move" => {
                        // [r33-edit] The Edit tool's junction drag, let go:
                        // the end of a built street moved 6 m.
                        let id = road_ids[(road_ids.len() * (3 * k + 2) / 7).min(road_ids.len() - 1)];
                        let mut g = w.master.gestures[&id].clone();
                        let n = g.points().len();
                        let at = g.points()[n - 1] + Vec2::new(6.0, 0.0);
                        g.move_point(n - 1, at);
                        w.set_gesture(id, g, true);
                    }
                    _ => {
                        let c = mid + side * 25.0;
                        w.add_gesture(Gesture::Zone { polygon: vec![c, c + Vec2::new(50.0, 0.0), c + Vec2::new(50.0, 50.0), c + Vec2::new(0.0, 50.0)], land_use: LandUse::Commercial });
                    }
                }
                sections("");
                let t = Instant::now();
                let check = w.active_project_check();
                let enter = ms(t);
                if std::env::var_os("ND_ENTER").is_some() {
                    sections("enter");
                }
                sections("");
                let t = Instant::now();
                let ok = w.try_implement();
                let imp = ms(t);
                times.entry((ki, k)).or_default().push((enter, imp));
                if rep > 0 {
                    continue;
                }
                println!("{kind} {k} at ({:.0},{:.0}): Enter {enter:.0} ms, implement {imp:.0} ms, ok {}, refusal {:?}", mid.x, mid.y, ok.is_ok(), check.refusal.map(|s| s.chars().take(50).collect::<String>()));
                sections("steps");
                // [r33-edit] What the implement rebuilt where the works
                // touched, against the same rebuilt whole.
                if std::env::var_os("ND_CHECK").is_some() {
                    let gaps = w.incremental_vs_full();
                    println!("  incremental vs whole: {}", if gaps.is_empty() { "the same".to_string() } else { gaps.join("; ") });
                    sections("");
                }
                if fp {
                    let area: f64 = w.parcels.parcels.iter().map(|p| p.area as f64).sum();
                    println!("  parcels {kind} {k}: {} over {area:.1} m2", w.parcels.parcels.len());
                    // The bus stops the edit moved, and those it took.
                    let stops = |w: &World| w.transit.routes.values().flat_map(|r| r.stops.iter().map(|s| s.pos)).collect::<Vec<_>>();
                    let (before, after) = (stops(&loaded), stops(&w));
                    let moved = before.iter().filter(|p| !after.iter().any(|q| q.distance(**p) <= 0.05)).count();
                    println!("  bus stops {kind} {k}: {} before, {} after, {moved} not where they stood", before.len(), after.len());
                    let (h, _) = w.fingerprint().expect("fingerprint");
                    let mut mind = nd_minds::RuleBasedMind::default();
                    for _ in 0..60 {
                        w.tick(&mut mind);
                    }
                    let (h2, _) = w.fingerprint().expect("fingerprint");
                    println!("  fingerprint {kind} {k}: {h:016x}, an hour on {h2:016x}, buildings {} lots {} treasury {:.2}", w.buildings.len(), w.lots.len(), w.economy.treasury);
                    sections("");
                }
            }
        }
        }
        if reps > 1 {
            for ((ki, k), t) in &times {
                let of = |pick: fn(&(f64, f64)) -> f64| {
                    let mut v: Vec<f64> = t.iter().map(pick).collect();
                    v.sort_by(f64::total_cmp);
                    format!("{:.0} ({:.0}-{:.0})", v[v.len() / 2], v[0], v[v.len() - 1])
                };
                println!("{} {k}, {reps} times: Enter {} ms, implement {} ms", KINDS[*ki], of(|t| t.0), of(|t| t.1));
            }
        }
    }

    // A zoning brush stroke: six dabs of 60 m squares along a street.
    if let Some((a, b)) = streets.first() {
        let mut w = loaded.exact_copy();
        let mut gesture = None;
        let mut frames = Vec::new();
        for f in 0..6 {
            let c = a.lerp(*b, f as f32 / 6.0);
            let sq = vec![c + Vec2::new(-30.0, -30.0), c + Vec2::new(30.0, -30.0), c + Vec2::new(30.0, 30.0), c + Vec2::new(-30.0, 30.0)];
            let ids = w.parcels.in_polygon(&sq);
            let t = Instant::now();
            let (g, _) = w.paint_parcels_with(&ids, Some(LandUse::Commercial), None, gesture);
            gesture = g;
            let _ = w.active_project_check();
            frames.push(ms(t));
        }
        sections("zone brush");
        println!("zoning brush: per dab {:?} ms", frames.iter().map(|x| x.round()).collect::<Vec<_>>());

        // A district brush stroke.
        let mut w = loaded.exact_copy();
        let id = w.create_district(None).expect("district");
        let mut frames = Vec::new();
        for f in 0..6 {
            let c = a.lerp(*b, f as f32 / 6.0);
            let t = Instant::now();
            let _ = w.paint_district_circle(c, 40.0, id);
            frames.push(ms(t));
        }
        sections("district brush");
        println!("district brush: per dab {:?} ms", frames.iter().map(|x| (x * 10.0).round() / 10.0).collect::<Vec<_>>());
    }
}
