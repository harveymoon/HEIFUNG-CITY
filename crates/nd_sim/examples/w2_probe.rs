//! [r19-feat3] (W2) The ways near a point on a save: their kind, levels,
//! earthwork hold and the road against the ground beside it. Not part of
//! the game.
//!
//! cargo run --profile fast -p nd_sim --example w2_probe -- <save.ron> x y r
use glam::Vec2;
use nd_sim::World;

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let w = World::read_save(&args[1]).expect("load");
    let f: Vec<f32> = args[2..5].iter().map(|s| s.parse().unwrap()).collect();
    let (p, r) = (Vec2::new(f[0], f[1]), f[2]);
    println!("relief {} ground at p {:.2} surface {:.2}", w.relief, w.ground_height(p), w.surface_height(p));
    for sid in w.roads.segments_in_box(p - Vec2::splat(r), p + Vec2::splat(r)) {
        let s = w.roads.segment(sid);
        if !s.alive {
            continue;
        }
        let (a, b) = w.roads.segment_points(sid);
        let hold = nd_sim::landscape::earthwork_hold(&w.landscape, &w.roads, &w.road_z, &w.road_inner, sid);
        println!(
            "seg {:?} kind {:?} ({:.1},{:.1})->({:.1},{:.1}) lv {:.1}/{:.1} bridge {} viaduct {} tunnel {} hw {:.1} corridor {:.1} hold {:?}",
            sid, s.kind, a.x, a.y, b.x, b.y, w.roads.node(s.a).level, w.roads.node(s.b).level, s.bridge, s.viaduct, s.tunnel, s.half_width(), s.corridor_half_width(), hold
        );
        let dir = (b - a).normalize_or_zero();
        let side = Vec2::new(-dir.y, dir.x);
        for k in 0..=4 {
            let t = k as f32 / 4.0;
            let q = a.lerp(b, t);
            let rz = w.road_height(sid, t);
            let gs: Vec<String> = [-12.0f32, -8.0, -5.0, 5.0, 8.0, 12.0].iter().map(|o| format!("{:+.1}", w.ground_height(q + side * *o) - rz)).collect();
            println!("   t {:.2} road {:.2} ground-road at side offsets -12,-8,-5,5,8,12: {}", t, rz, gs.join(" "));
        }
    }
}
