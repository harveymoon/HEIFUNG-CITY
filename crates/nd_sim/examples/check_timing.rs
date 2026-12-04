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
//! refactor: the same city).
use nd_sim::plan::Gesture;
use nd_sim::roads::RoadKind;
use nd_sim::{LandUse, Vec2, World};
use std::time::Instant;

fn sections(what: &str) {
    #[cfg(feature = "profile")]
    {
        let mut rows: Vec<_> = nd_sim::prof::take().into_iter().filter(|(_, e)| e.total > 0.002 || matches!(e.calls, 1..=9)).collect();
        rows.sort_by(|a, b| b.1.total.total_cmp(&a.1.total));
        let list: Vec<String> = rows.iter().take(40).map(|(n, e)| format!("{n} x{} {:.0}ms", e.calls, e.total * 1000.0)).collect();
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
        let mut w = loaded.clone();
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
        let t = Instant::now();
        let ok = w.try_implement();
        let imp = ms(t);
        sections("implement");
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
        let mut w = loaded.clone();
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

    // A zoning brush stroke: six dabs of 60 m squares along a street.
    if let Some((a, b)) = streets.first() {
        let mut w = loaded.clone();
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
        let mut w = loaded.clone();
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
