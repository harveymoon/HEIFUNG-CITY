//! [r39-roads] Checks on saved cities, round 39's roads lane.
//!
//! `cargo run --profile fast -p nd_sim --features probes --example r39_roads_probe -- <cmd> ...`
//! - `bridges <save.ron> [x y r]`: every footbridge whose stairs or deck ends
//!   stand in a street's lanes, and how many do not;
//!   with a point, every footbridge round it.
//! - `turns <save.ron>`: the permitted turns (not U-turns) that sweep more
//!   than 180 degrees, and the entries of roundabouts that turn more than 120.
//! - `water <save.ron>`: built lots whose ground is under the water.

use nd_sim::traffic::LaneKind;
use nd_sim::{Vec2, World};

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let w = World::read_save(&args[2]).expect("load");
    match args[1].as_str() {
        "bridges" => bridges(&w, &args[3..]),
        "turns" => turns(&w),
        "water" => {
            let under = w.lots_under_water();
            println!("{}: {} built lots, {} under the water", args[2], w.lots.values().filter(|l| l.building.is_some()).count(), under.len());
            for id in under {
                let l = &w.lots[id];
                println!("  {id:?} {:?} at ({:.0},{:.0}) pad {:.2}", l.building.and_then(|b| w.buildings.get(b)).map(|b| &b.name), l.center.x, l.center.y, w.lot_pad(id));
            }
        }
        _ => eprintln!("bridges | turns | water"),
    }
}

/// Over the asphalt of any street at grade (whatever pavement of another
/// street also lies there: a stair stands on one thing or the other).
fn in_lanes(w: &World, p: Vec2) -> bool {
    w.roads.segments_near(p, 14.0).into_iter().any(|sid| {
        let s = w.roads.segment(sid);
        let (a, b) = w.roads.segment_points(sid);
        let (t, q) = nd_sim::geom::project_on_segment(p, a, b);
        s.is_street() && !s.tunnel && w.roads.segment_level(sid, t).abs() < 2.0 && q.distance(p) < s.half_width() - 0.3
    })
}

fn bridges(w: &World, at: &[String]) {
    let near = (at.len() >= 3).then(|| (Vec2::new(at[0].parse().unwrap(), at[1].parse().unwrap()), at[2].parse::<f32>().unwrap()));
    let (mut n, mut bad) = (0, 0);
    for f in &w.walk.footbridges {
        let c = &w.walk.crossings[f.crossing as usize];
        n += 1;
        let ends: Vec<String> = (0..2)
            .map(|i| {
                let foot = in_lanes(w, f.foot[i]);
                let top = in_lanes(w, f.top[i]);
                format!("{:?}{} top ({:.0},{:.0}){} foot ({:.0},{:.0}){}", f.stairs[i].kind, if f.joined[i] { " joined" } else { "" }, f.top[i].x, f.top[i].y, if top { " IN ROAD" } else { "" }, f.foot[i].x, f.foot[i].y, if foot { " IN ROAD" } else { "" })
            })
            .collect();
        let wrong = ends.iter().any(|e| e.contains("IN ROAD"));
        bad += wrong as usize;
        if near.map_or(wrong, |(p, r)| c.mid.distance(p) < r) {
            println!("  crossing {} {:?} at ({:.0},{:.0}) seg {} node {:?} ramp {} ring {} closed {}: {}", f.crossing, c.kind, c.mid.x, c.mid.y, c.segment.0, c.node.map(|n| n.0), c.ramp, c.ring, c.closed, ends.join(" | "));
        }
    }
    println!("{n} footbridges, {bad} with an end in the road");
}

fn turns(w: &World) {
    let net = &w.traffic.net;
    let (mut n, mut loops, mut sharp) = (0, 0, 0);
    for l in &net.lanes {
        let LaneKind::Connector { node, .. } = l.kind else { continue };
        if !l.permitted || l.uturn {
            continue;
        }
        n += 1;
        let pts = &l.points;
        let sweep: f32 = pts.windows(3).map(|p| (p[1] - p[0]).angle_to(p[2] - p[1])).filter(|a| a.is_finite()).sum::<f32>().to_degrees();
        let into_ring = w.roads.ring_of_node(node).is_some();
        if sweep.abs() > 180.0 {
            loops += 1;
            println!("  LOOP node {} at ({:.0},{:.0}) sweeps {sweep:.0} len {:.1} {:?}", node.0, pts[0].x, pts[0].y, l.length, pts.iter().map(|p| (p.x, p.y)).collect::<Vec<_>>());
        } else if into_ring && sweep.abs() > 120.0 {
            sharp += 1;
            println!("  SHARP ring node {} at ({:.0},{:.0}) sweeps {sweep:.0} len {:.1}", node.0, pts[0].x, pts[0].y, l.length);
        }
    }
    let mut worst = 0.0f32;
    let mut uneven = 0;
    for l in &net.lanes {
        let Some(r) = l.right else { continue };
        let r = &net.lanes[r as usize];
        let off = (r.start() - l.start()).dot((l.end() - l.start()).normalize_or_zero()).abs().max((r.length - l.length).abs());
        uneven += (off > 0.05) as usize;
        worst = worst.max(off);
    }
    println!("{uneven} pairs of lanes side by side not level, worst {worst:.1} m");
    println!("{n} permitted turns, {loops} loops, {sharp} sharp at a roundabout");
}
