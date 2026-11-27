//! [r19-flags] Flag 31: landing a road from a raised road onto the ground
//! next to a ring. Dumps the roads and rings round a point of a city, and
//! with `ND_RAMP=x0,y0,l0;x1,y1,l1;...` adds that road (points and levels
//! above the ground), builds it and prints where its ends were built.
//!
//! `r19_ramp_probe <save.ron> [x,y] [radius]`. Not part of the game.
use nd_sim::roads::{RoadKind, SegmentId};
use nd_sim::{Gesture, Vec2, World};

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let mut w = World::read_save(&args[1]).expect("load");
    let at: Vec<f32> = args.get(2).map_or(vec![309.7, 814.2], |s| s.split(',').filter_map(|v| v.parse().ok()).collect());
    let at = Vec2::new(at[0], at[1]);
    let r: f32 = args.get(3).and_then(|s| s.parse().ok()).unwrap_or(120.0);
    let dump = |w: &World| {
        for (k, ring) in w.roads.rings.iter().enumerate() {
            if ring.center.distance(at) < r + ring.radius {
                println!("ring {k}: centre ({:.1}, {:.1}) radius {:.1} level {:.1} lanes {}", ring.center.x, ring.center.y, ring.radius, ring.level, ring.lanes);
            }
        }
        for sid in w.roads.segments_in_box(at - Vec2::splat(r), at + Vec2::splat(r)) {
            let s = w.roads.segment(sid);
            if !s.alive || s.kind == RoadKind::Rail {
                continue;
            }
            let (a, b) = w.roads.segment_points(sid);
            let (la, lb) = (w.roads.node(s.a).level, w.roads.node(s.b).level);
            println!(
                "seg {} {:?} lanes {}+{} ring {} viaduct {} ramp {}: ({:.1}, {:.1}) L{la:.1} n{} -> ({:.1}, {:.1}) L{lb:.1} n{}  grade {:.1}%",
                sid.0,
                s.kind,
                s.lanes_fwd,
                s.lanes_bwd,
                s.ring,
                s.viaduct,
                s.ramp,
                a.x,
                a.y,
                s.a.0,
                b.x,
                b.y,
                s.b.0,
                ((w.road_height(sid, 1.0) - w.road_height(sid, 0.0)) / a.distance(b).max(0.1)) * 100.0
            );
        }
    };
    dump(&w);
    if let Ok(spec) = std::env::var("ND_RAMP") {
        let mut pts = Vec::new();
        let mut levels = Vec::new();
        for p in spec.split(';') {
            let v: Vec<f32> = p.split(',').filter_map(|s| s.trim().parse().ok()).collect();
            pts.push(Vec2::new(v[0], v[1]));
            levels.push(v.get(2).copied().unwrap_or(0.0));
        }
        let before: Vec<SegmentId> = w.roads.segments_in_box(at - Vec2::splat(r * 3.0), at + Vec2::splat(r * 3.0)).into_iter().filter(|&s| w.roads.segment(s).alive).collect();
        w.project = None;
        let lanes = std::env::var("ND_LANES").ok().and_then(|s| s.parse().ok()).unwrap_or(2u8);
        w.add_gesture(Gesture::Road { points: pts.clone(), lanes_fwd: lanes, lanes_bwd: lanes, curved: false, kind: RoadKind::Street, elevation: levels.clone(), car_only: None });
        w.implement();
        println!("--- after adding {pts:?} levels {levels:?}");
        for sid in w.roads.segments_in_box(at - Vec2::splat(r * 3.0), at + Vec2::splat(r * 3.0)) {
            if !w.roads.segment(sid).alive || before.contains(&sid) {
                continue;
            }
            let s = w.roads.segment(sid);
            let (a, b) = w.roads.segment_points(sid);
            println!("new seg {} ring {} viaduct {}: ({:.1}, {:.1}) L{:.1} -> ({:.1}, {:.1}) L{:.1}", sid.0, s.ring, s.viaduct, a.x, a.y, w.roads.node(s.a).level, b.x, b.y, w.roads.node(s.b).level);
        }
    }
}
