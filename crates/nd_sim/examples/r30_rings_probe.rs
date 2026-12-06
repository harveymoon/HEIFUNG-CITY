//! [r30-roads] Step 4 (one laying function) on a save.
//!
//! `r30_rings_probe <save.ron> [x y r]`: the gestures, rings and built
//! pieces round a point (default the nested rings of DC2 day 63, PT31-29).
//! `r30_rings_probe --all <save.ron>...`: every road of the plan drawn again
//! now, its preview (`World::lay_preview`) against what the build lays for
//! it (`World::preview_vs_build`): how many match within 1.5 m, the worst.
//!
//! `cargo run --profile fast -p nd_sim --features probes --example r30_rings_probe -- ...`

use glam::Vec2;
use nd_sim::plan::Gesture;
use nd_sim::World;
use std::time::Instant;

fn all(path: &str) {
    let t = Instant::now();
    let w = World::read_save(path).unwrap_or_else(|e| panic!("{path}: {e}"));
    let ids: Vec<_> = w.master.gestures.iter().filter(|(_, g)| g.is_road()).map(|(id, _)| *id).collect();
    let (mut ok, mut bad) = (0, Vec::new());
    for id in &ids {
        let Some(c) = w.preview_vs_build(*id) else { continue };
        if c.matches(1.5) {
            ok += 1;
        } else {
            bad.push((id.0, c));
        }
    }
    bad.sort_by(|a, b| b.1.built_off.0.max(b.1.shown_off.0).total_cmp(&a.1.built_off.0.max(a.1.shown_off.0)));
    println!("{path}: {} roads, preview == build within 1.5 m: {ok}, otherwise {} ({:.0} s)", ids.len(), bad.len(), t.elapsed().as_secs_f32());
    for (id, c) in bad.iter().take(12) {
        println!("  road {id}: built point {:.1} m off the preview at ({:.0},{:.0}), preview point {:.1} m off at ({:.0},{:.0}), lengths {:.0} / {:.0} m", c.built_off.0, c.built_off.1.x, c.built_off.1.y, c.shown_off.0, c.shown_off.1.x, c.shown_off.1.y, c.built_len, c.shown_len);
    }
}

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    if a[0] == "--all" {
        for p in &a[1..] {
            all(p);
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
