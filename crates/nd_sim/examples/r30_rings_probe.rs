//! [r30-roads] Step 4 (one laying function) on a save.
//!
//! `r30_rings_probe <save.ron> [x y r]`: the gestures, rings and built
//! pieces round a point (default the nested rings of DC2 day 63, PT31-29).
//! `r30_rings_probe --all <save.ron>...`: every road of the plan drawn again
//! now, its preview (`World::lay_preview`) against what the build lays for
//! it (`World::preview_vs_build`): how many match within 1.5 m, every one
//! that does not. `--all --expect <save.ron>...`: the regression check,
//! exit 1 when a road outside the known list (`KNOWN`) differs.
//!
//! `cargo run --profile fast -p nd_sim --features probes --example r30_rings_probe -- ...`

use glam::Vec2;
use nd_sim::plan::Gesture;
use nd_sim::World;
use std::time::Instant;

/// [r30-roads] The regression saves' roads whose preview is known not to be
/// the road built (save file stem, road), worst gap in metres as last
/// measured (second fix pass, 2026-12-06): `--all --expect` fails on any
/// other road, or on one of these grown more than 1 m worse. Filed in
/// todo.md ("preview == build leftovers"); delete a row when its road
/// matches. 19 left (30 before the second fix pass: the ring join is one
/// rule, a piece the road splits itself is counted, kept ring ends hold).
/// - DC2 81-90 (both days): arms of one ring whose joins the build merges
///   and spaces again when the road is laid as the newest (other arms move
///   up to 11 m); the preview pins to the ring as it stands.
/// - big82 167: a one-way street starting inside a ring (a 20 m chord the
///   build drops); 253: a 7 m end off; 292: a looped path, every piece in
///   place (0.0 m) but the preview counts one stretch twice (15 m).
const KNOWN: &[(&str, u64, f32)] = &[
    ("dc2_d68", 90, 11.2),
    ("dc2_d68", 84, 8.4),
    ("dc2_d68", 89, 8.0),
    ("dc2_d68", 81, 6.4),
    ("dc2_d68", 85, 5.8),
    ("dc2_d68", 82, 3.6),
    ("dc2_d68", 86, 2.8),
    ("dc2_d68", 83, 2.0),
    ("dc2_d63_pt31_29", 90, 11.2),
    ("dc2_d63_pt31_29", 84, 8.4),
    ("dc2_d63_pt31_29", 89, 8.0),
    ("dc2_d63_pt31_29", 81, 6.4),
    ("dc2_d63_pt31_29", 85, 5.8),
    ("dc2_d63_pt31_29", 82, 3.6),
    ("dc2_d63_pt31_29", 86, 2.8),
    ("dc2_d63_pt31_29", 83, 2.0),
    ("big82", 167, 29.6),
    ("big82", 253, 7.3),
    ("big82", 292, 7.5),
];

fn all(path: &str, expect: bool) -> bool {
    let t = Instant::now();
    let w = World::read_save(path).unwrap_or_else(|e| panic!("{path}: {e}"));
    let stem = std::path::Path::new(path).file_stem().and_then(|s| s.to_str()).unwrap_or(path).to_string();
    let ids: Vec<_> = w.master.gestures.iter().filter(|(_, g)| matches!(g, Gesture::Road { .. })).map(|(id, _)| *id).collect();
    let rings = w.master.gestures.values().filter(|g| matches!(g, Gesture::Roundabout { .. })).count();
    let (mut ok, mut bad, mut none) = (0, Vec::new(), 0);
    for id in &ids {
        let Some(c) = w.preview_vs_build(*id) else {
            none += 1;
            continue;
        };
        if c.matches(1.5) {
            ok += 1;
        } else {
            bad.push((id.0, c));
        }
    }
    bad.sort_by(|a, b| b.1.built_off.0.max(b.1.shown_off.0).total_cmp(&a.1.built_off.0.max(a.1.shown_off.0)));
    println!("{path}: {} roads (and {rings} roundabouts, not compared), preview == build within 1.5 m: {ok}, otherwise {}, not laid {none} ({:.0} s)", ids.len(), bad.len(), t.elapsed().as_secs_f32());
    let mut pass = true;
    for (id, c) in bad.iter() {
        let worst = c.built_off.0.max(c.shown_off.0);
        let known = KNOWN.iter().find(|k| k.0 == stem && k.1 == *id);
        let verdict = match known {
            Some(k) if worst <= k.2 + 1.0 => "known",
            Some(_) => "WORSE",
            None => "NEW",
        };
        if verdict != "known" {
            pass = false;
        }
        println!("  road {id}: built point {:.1} m off the preview at ({:.0},{:.0}), preview point {:.1} m off at ({:.0},{:.0}), lengths {:.0} / {:.0} m{}", c.built_off.0, c.built_off.1.x, c.built_off.1.y, c.shown_off.0, c.shown_off.1.x, c.shown_off.1.y, c.built_len, c.shown_len, if expect { format!(" [{verdict}]") } else { String::new() });
        if !expect {
            println!("    (\"{stem}\", {id}, {worst:.1}),");
        }
    }
    pass
}

/// Median milliseconds of `n` runs of `f`.
fn ms<T>(n: usize, mut f: impl FnMut() -> T) -> f64 {
    let mut v: Vec<f64> = (0..n)
        .map(|_| {
            let t = Instant::now();
            std::hint::black_box(f());
            t.elapsed().as_secs_f64() * 1000.0
        })
        .collect();
    v.sort_by(f64::total_cmp);
    v[n / 2]
}

/// [r30-roads] `--draw <save.ron>`: the drawing side timed (what runs on
/// each pointer move of the Road tool and on Enter) for some of the city's
/// roads drawn again as new ones, median of 5 runs each.
fn draw(path: &str) {
    use nd_sim::roads::WaySpec;
    let w = World::read_save(path).unwrap_or_else(|e| panic!("{path}: {e}"));
    println!("{path}: {} pieces, {} nodes", w.roads.alive_segments().count(), w.roads.nodes.len());
    let picks: Vec<_> = w
        .master
        .gestures
        .iter()
        .filter_map(|(id, g)| match g {
            Gesture::Road { points, lanes_fwd, lanes_bwd, kind, car_only, .. } if *kind == nd_sim::roads::RoadKind::Street && points.len() >= 2 => Some((*id, g.clone(), WaySpec::new(*kind, *lanes_fwd, *lanes_bwd, *car_only), points.clone())),
            _ => None,
        })
        .step_by(29)
        .take(6)
        .collect();
    let mut rows: Vec<(&str, Vec<f64>)> = ["clone city roads", "clone + add_polyline (old hologram copy)", "plan_road_laid (round, rules, lay_preview, traps)", "  lay_preview alone", "  of it: weld whole network", "  of it: weld new nodes only", "road_pillar_plan", "road_takes (red outlines)", "steep_legs", "structures_in_way", "Enter: add to project + project_check (trial)"].iter().map(|n| (*n, Vec::new())).collect();
    for (id, g, spec, points) in &picks {
        let levels = g.road_levels();
        let req = nd_sim::DrawRequest::new(points.clone(), levels.clone(), spec.kind, spec.lanes_fwd, spec.lanes_bwd, spec.car_only);
        rows[0].1.push(ms(5, || w.roads.clone()));
        rows[1].1.push(ms(5, || {
            let mut n = w.roads.clone();
            n.add_polyline_use(points, &levels, spec.lanes_fwd, spec.lanes_bwd, spec.kind, spec.car_only);
            n
        }));
        rows[2].1.push(ms(5, || w.plan_road_laid(&req)));
        let laid = w.lay_preview(None, points, &levels, *spec);
        rows[3].1.push(ms(5, || w.lay_preview(None, points, &levels, *spec)));
        let first = w.roads.nodes.len();
        let copy = ms(5, || laid.roads.clone());
        rows[4].1.push(ms(5, || laid.roads.clone().weld_close_street_nodes()) - copy);
        rows[5].1.push(ms(5, || laid.roads.clone().weld_close_street_nodes_from(first)) - copy);
        rows[6].1.push(ms(5, || w.road_pillar_plan(points, &levels, *spec)));
        rows[7].1.push(ms(5, || w.road_takes(points, &levels, *spec)));
        rows[8].1.push(ms(5, || w.steep_legs(points, &levels, spec.kind)));
        rows[9].1.push(ms(5, || w.structures_in_way(points, &levels, *spec)));
        let mut c = w.exact_copy();
        c.start_project();
        let mut g2 = g.clone();
        if let Gesture::Road { points, .. } = &mut g2 {
            for p in points.iter_mut() {
                *p += Vec2::new(3.0, 3.0);
            }
        }
        c.add_gesture(g2);
        let t = Instant::now();
        let check = c.active_project_check();
        rows[10].1.push(t.elapsed().as_secs_f64() * 1000.0);
        println!("  road {} ({} points, {}+{} {:?}): drawn again, check blockers {}", id.0, points.len(), spec.lanes_fwd, spec.lanes_bwd, spec.car_only, check.blockers.len());
    }
    for (name, v) in &rows {
        let mean = v.iter().sum::<f64>() / v.len().max(1) as f64;
        let max = v.iter().copied().fold(0.0, f64::max);
        println!("  {name:<55} mean {mean:7.1} ms  max {max:7.1} ms");
    }
}

/// [r30-roads] `--asdrawn <save.ron>`: PT31-29's open choice. A city laid
/// before laying rules 2 keeps the road ends a ring moved (its ways keep the
/// old ring rule, `legacy_ways`); this lists those roads (the load message,
/// `World::ring_kept`) and what laying them as they were drawn instead
/// would pull down (the relay's dry run).
fn as_drawn(path: &str) {
    let mut w = World::read_save(path).unwrap_or_else(|e| panic!("{path}: {e}"));
    let kept = w.relay_dry_run();
    let listed = w.load_report.as_ref().map(|r| r.ring_kept.clone()).unwrap_or_default();
    for k in &listed {
        println!("  {}", k.line());
        if let Some(l) = w.legacy_ways.as_mut() {
            l.forget(k.way);
        }
    }
    let drawn = w.relay_dry_run();
    println!("{path}: road ends kept where the old ring rule built them (the load lists them): {} ({} in projects)", listed.len(), listed.iter().filter(|k| k.project.is_some()).count());
    println!("  kept as built: {}", kept.line());
    println!("  laid as drawn: {}", drawn.line());
    for (_, name, c) in &drawn.demolished {
        println!("    would come down: {name} at ({:.0},{:.0})", c.x, c.y);
    }
}

/// `--road <save.ron> <id>...`: one road of the known list in detail: its
/// gesture, the rings near it, the pieces built for it in the city as
/// saved, and the preview against the build as the check lays them.
fn road(path: &str, ids: &[u64]) {
    let w = World::read_save(path).unwrap_or_else(|e| panic!("{path}: {e}"));
    for &id in ids {
        let gid = nd_sim::plan::GestureId(id);
        let Some(g) = w.master.gestures.get(&gid) else { println!("road {id}: none"); continue };
        let Gesture::Road { points, lanes_fwd, lanes_bwd, kind, elevation, car_only, curved } = g else { continue };
        println!("road {id}: {kind:?} {lanes_fwd}+{lanes_bwd} use {car_only:?} curved {curved} legacy {:?}", w.legacy_ways.as_ref().and_then(|l| l.0.get(&gid)));
        for (i, p) in points.iter().enumerate() {
            println!("  point {i} ({:.1},{:.1}) level {:.2}", p.x, p.y, elevation.get(i).copied().unwrap_or(0.0));
        }
        let line = g.road_polyline();
        for (rid, r) in w.master.roundabouts() {
            let d = line.iter().map(|p| (p.distance(r.center) - r.radius).abs()).fold(f32::INFINITY, f32::min);
            if d < 30.0 {
                println!("  ring {} at ({:.0},{:.0}) r {:.0} level {:.1}: line comes {:.1} m from its circle; meets {}", rid.0, r.center.x, r.center.y, r.radius, r.level, d, nd_sim::roads::ring_meets(&r, &line, &g.road_levels()));
            }
        }
        let built: Vec<_> = w.roads.alive_segments().filter(|(_, s)| s.way == Some(id)).map(|(sid, _)| w.roads.segment_points(sid)).collect();
        let len: f32 = built.iter().map(|(a, b)| a.distance(*b)).sum();
        println!("  built in the city: {} pieces, {:.0} m", built.len(), len);
        for (a, b) in &built {
            println!("    ({:.1},{:.1})-({:.1},{:.1})", a.x, a.y, b.x, b.y);
        }
        println!("  check: {:?}", w.preview_vs_build(gid));
    }
}

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    if a[0] == "--roadsdiff" {
        // The road network as saved against as loaded: the first lines that differ.
        let p = a[1].clone();
        let raw = std::thread::Builder::new().stack_size(1 << 30).spawn(move || {
            let bytes = std::fs::read(&p).expect("read");
            let text = nd_sim::world::save_text(&bytes).expect("text");
            let w: World = ron::from_str(&text).expect("parse");
            ron::ser::to_string_pretty(&*w.roads, Default::default()).expect("ron")
        }).expect("thread").join().expect("parsed");
        let w = World::read_save(&a[1]).unwrap_or_else(|e| panic!("{e}"));
        let now = ron::ser::to_string_pretty(&*w.roads, Default::default()).expect("ron");
        println!("load report: {:?}", w.load_report.as_ref().map(|r| (r.from_version, r.relay.as_ref().map(|x| x.line()))));
        let (x, y): (Vec<&str>, Vec<&str>) = (raw.lines().collect(), now.lines().collect());
        println!("lines saved {} loaded {}", x.len(), y.len());
        let mut shown = 0;
        for (i, (l, m)) in x.iter().zip(y.iter()).enumerate() {
            if l != m && shown < 30 {
                println!("{i}: saved {l}
{i}: loaded {m}");
                shown += 1;
            }
        }
        return;
    }
    if a[0] == "--road" {
        let ids: Vec<u64> = a[2..].iter().map(|x| x.parse().expect("road id")).collect();
        road(&a[1], &ids);
        return;
    }
    if a[0] == "--highways" {
        // Highway pieces at grade, long and straight: where to draw a path
        // across one for the hologram shots.
        let w = World::read_save(&a[1]).unwrap_or_else(|e| panic!("{}: {e}", a[1]));
        for (sid, s) in w.roads.alive_segments().filter(|(_, s)| s.is_highway() && !s.viaduct && !s.tunnel && !s.bridge).filter(|(sid, _)| { let (p, q) = w.roads.segment_points(*sid); p.distance(q) > 40.0 && p.length() < 1200.0 }).take(8) {
            let (p, q) = w.roads.segment_points(sid);
            println!("highway {} ({:.0},{:.0})-({:.0},{:.0}) {}+{} level {:.1}", sid.0, p.x, p.y, q.x, q.y, s.lanes_fwd, s.lanes_bwd, w.roads.node(s.a).level);
        }
        return;
    }
    if a[0] == "--asdrawn" {
        for p in &a[1..] {
            as_drawn(p);
        }
        return;
    }
    if a[0] == "--draw" {
        for p in &a[1..] {
            draw(p);
        }
        return;
    }
    if a[0] == "--all" {
        let expect = a.get(1).is_some_and(|x| x == "--expect");
        let mut pass = true;
        for p in a[1..].iter().filter(|p| *p != "--expect") {
            pass &= all(p, expect);
        }
        if expect {
            println!("{}", if pass { "preview == build: only the known roads differ" } else { "preview == build: FAILED (a road not in KNOWN, or worse)" });
            std::process::exit(if pass { 0 } else { 1 });
        }
        return;
    }
    let w = World::read_save(&a[0]).unwrap_or_else(|e| panic!("{}: {e}", a[0]));
    let at = if a.len() >= 3 { Vec2::new(a[1].parse().unwrap(), a[2].parse().unwrap()) } else { Vec2::new(-750.5, -1355.4) };
    let reach: f32 = a.get(3).and_then(|r| r.parse().ok()).unwrap_or(160.0);
    for (id, g) in &w.master.gestures {
        match g {
            Gesture::Road { points, lanes_fwd, lanes_bwd, curved, kind, elevation, car_only } if points.iter().any(|p| p.distance(at) < reach) => {
                println!("road g{} {:?} {}+{} curved {} car_only {:?} elev {:?}", id.0, kind, lanes_fwd, lanes_bwd, curved, car_only, elevation);
                println!("   pts {:?}", points.iter().map(|p| (p.x, p.y)).collect::<Vec<_>>());
            }
            Gesture::Roundabout { center, radius, lanes, level } if center.distance(at) < reach + radius => {
                println!("ring g{} centre ({:.1},{:.1}) r {:.1} lanes {} level {}", id.0, center.x, center.y, radius, lanes, level);
            }
            _ => {}
        }
    }
    for (sid, s) in w.roads.alive_segments() {
        let (p, q) = w.roads.segment_points(sid);
        if (p.distance(at) < reach || q.distance(at) < reach) && !s.ring {
            let name = w.streets.of(sid).map(|s| s.name.clone()).unwrap_or_default();
            println!("seg {} way {:?} ({:.1},{:.1})-({:.1},{:.1}) {}+{} '{}'", sid.0, s.way, p.x, p.y, q.x, q.y, s.lanes_fwd, s.lanes_bwd, name);
        }
    }
}
