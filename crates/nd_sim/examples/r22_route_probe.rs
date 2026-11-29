//! [r22-fix] Harvey's flags 22-23 of 2026-11-28: does a selected walker's
//! route line follow the height they will really walk at? Loads a save,
//! picks people walking or riding with a raised stretch (an elevated path,
//! a footbridge, a bridge, a tunnel) on the rest of their path, and compares
//! two drawings of the route ahead against the heights the figure is then
//! drawn at (`drawn_height`) as they walk it over the next ticks:
//! - old: through the path's nodes only, each at `walk_at`'s height (the
//!   app's drawing up to round 21);
//! - new: `rider_pose::route_ahead` (every 2 m, the figure's own sum).
//!
//! Also counts "bounces" in each drawing: a rise or fall of more than 1.5 m
//! over less than 4 m along, there and back within 30 m.
//!
//! `cargo run -p nd_sim --example r22_route_probe --profile fast -- <save> [ticks] [people]`
use nd_minds::{HybridMind, MockBackend};
use nd_sim::rider_pose::{drawn_height, route_ahead};
use nd_sim::{Activity, Vec2, World};

/// The app's old `overlay::selection::walk_at`.
fn walk_at(w: &World, from: Option<Vec2>, q: Vec2) -> f32 {
    let ground = w.surface_height_near(q, w.ground_height(q));
    match from {
        Some(a) if a.distance(q) > 1e-3 => w.way_height_on_leg(a, q, q).unwrap_or(ground) + w.walk.level_on_leg(a, q, q).max(0.0),
        _ => ground,
    }
}

/// The height of a polyline (points with heights) at the point nearest `p`
/// within `from..` (searching a little way on from the last match).
fn height_near(line: &[(Vec2, f32)], p: Vec2, from: &mut usize) -> Option<(f32, f32)> {
    let mut best: Option<(f32, f32, usize)> = None;
    let end = (*from + 400).min(line.len().saturating_sub(1));
    for k in *from..end {
        let (a, za) = line[k];
        let (b, zb) = line[k + 1];
        let (t, q) = nd_sim::geom::project_on_segment(p, a, b);
        let d = q.distance(p);
        if best.is_none_or(|(bd, _, _)| d < bd) {
            best = Some((d, za + (zb - za) * t, k));
        }
    }
    let (d, z, k) = best?;
    *from = k;
    Some((d, z))
}

/// Bounces: up (or down) more than 1.5 m within 4 m along, and back within 30 m.
fn bounces(line: &[(Vec2, f32)]) -> usize {
    let mut n = 0;
    let mut k = 0;
    while k + 1 < line.len() {
        let (a, za) = line[k];
        let mut along = 0.0;
        let mut j = k + 1;
        let mut jumped = None;
        while j < line.len() && along < 4.0 {
            along += line[j - 1].0.distance(line[j].0);
            if (line[j].1 - za).abs() > 1.5 {
                jumped = Some(j);
                break;
            }
            j += 1;
        }
        if let Some(j) = jumped {
            let mut along2 = 0.0;
            let mut back = false;
            for m in j + 1..line.len() {
                along2 += line[m - 1].0.distance(line[m].0);
                if along2 > 30.0 {
                    break;
                }
                if (line[m].1 - za).abs() < 0.5 {
                    back = true;
                    break;
                }
            }
            if back {
                n += 1;
            }
            k = j;
        } else {
            k += 1;
        }
        let _ = a;
    }
    n
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let mut w = World::read_save(&args[1]).expect("load");
    let ticks: usize = args.get(2).and_then(|s| s.parse().ok()).unwrap_or(40);
    let people: usize = args.get(3).and_then(|s| s.parse().ok()).unwrap_or(40);
    let mut minds = HybridMind::new(Box::new(MockBackend::default()));
    for _ in 0..3 {
        w.tick(&mut minds);
    }
    // People travelling with a raised stretch ahead (the new line rises 2 m+ over the ground).
    let mut picked = Vec::new();
    for (id, c) in w.citizens.iter() {
        let Activity::Traveling { path, idx, .. } = &c.activity else { continue };
        if path.len() < *idx + 4 {
            continue;
        }
        let new = route_ahead(&w, c, c.pos);
        let raised = new.iter().filter(|(p, z)| *z - w.ground_height(*p) > 2.5 || *z - w.ground_height(*p) < -2.5).count();
        if raised < 5 {
            continue;
        }
        if std::env::var("ND_DUMP").is_ok_and(|v| v == format!("{id:?}")) {
            let mut k = idx.saturating_sub(1);
            for (p, z) in &new {
                while k + 1 < path.len() && path[k].distance(*p) > 0.01 && path[k + 1].distance(*p) < 0.01 {
                    k += 1;
                }
                let nodes: Vec<String> = path.iter().filter(|q| q.distance(*p) < 0.01).map(|q| format!("node lvl {:.1} lifted {:?} deck {:?}", w.walk.level_at_node(*q), w.walk.lifted_at_node(*q), w.walk.deck_at_node(*q))).collect();
                println!("  ({:.1},{:.1}) z {:.2} ground {:.2} surface {:.2} {}", p.x, p.y, z, w.ground_height(*p), w.surface_height(*p), nodes.join(" "));
            }
        }
        let mut old = vec![(c.pos, drawn_height(&w, c, c.pos))];
        old.extend(path.iter().enumerate().skip(*idx).map(|(k, &q)| (q, walk_at(&w, k.checked_sub(1).map(|j| path[j]), q))));
        picked.push((id, old, new, 0usize, 0usize, Vec::<(f32, f32)>::new()));
        if picked.len() >= people {
            break;
        }
    }
    println!("{} people with a raised stretch ahead (of {} citizens)", picked.len(), w.citizens.len());
    for _ in 0..ticks {
        w.tick(&mut minds);
        for (id, old, new, ko, kn, errs) in picked.iter_mut() {
            let Some(c) = w.citizens.get(*id) else { continue };
            if !c.activity.is_traveling() {
                continue;
            }
            let z = drawn_height(&w, c, c.pos);
            let (Some((d_old, z_old)), Some((d_new, z_new))) = (height_near(old, c.pos, ko), height_near(new, c.pos, kn)) else { continue };
            if d_old < 3.0 && d_new < 3.0 {
                errs.push(((z_old - z).abs(), (z_new - z).abs()));
            }
        }
    }
    let (mut all_old, mut all_new) = (Vec::new(), Vec::new());
    let (mut b_old, mut b_new) = (0, 0);
    for (id, old, new, _, _, errs) in &picked {
        let c = &w.citizens[*id];
        let mo = errs.iter().map(|e| e.0).fold(0.0f32, f32::max);
        let mn = errs.iter().map(|e| e.1).fold(0.0f32, f32::max);
        let (bo, bn) = (bounces(old), bounces(new));
        b_old += bo;
        b_new += bn;
        all_old.extend(errs.iter().map(|e| e.0));
        all_new.extend(errs.iter().map(|e| e.1));
        let maxz = new.iter().map(|(p, z)| z - w.ground_height(*p)).fold(f32::MIN, f32::max);
        println!("{:?} {:?} at ({:.0},{:.0}) samples {} max err old {:.2} new {:.2}; bounces old {} new {}; highest {:.1} m over ground", id, c.mode, c.pos.x, c.pos.y, errs.len(), mo, mn, bo, bn, maxz);
    }
    let stat = |v: &mut Vec<f32>| {
        v.sort_by(f32::total_cmp);
        let n = v.len().max(1);
        (v.iter().sum::<f32>() / n as f32, v.get(n * 95 / 100).copied().unwrap_or(0.0), v.last().copied().unwrap_or(0.0), v.iter().filter(|&&e| e > 1.0).count())
    };
    let (mo, po, xo, bo) = stat(&mut all_old);
    let (mn, pn, xn, bn) = stat(&mut all_new);
    println!("route height vs the figure, {} samples: old mean {:.2} p95 {:.2} max {:.2} (>1 m: {}); new mean {:.2} p95 {:.2} max {:.2} (>1 m: {})", all_old.len(), mo, po, xo, bo, mn, pn, xn, bn);
    println!("bounces: old {b_old}, new {b_new}");
}
