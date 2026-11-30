//! [sc-street] Does loading a save change the shape of its roads? Loads a
//! save and prints what the built ground made of it: every way's level
//! (node levels and heights), the bridge, viaduct and ramp flags, the
//! underpasses (decks and cuts) and the built ground sampled every 4 m
//! along every way and 12 m to each side of it, with a hash of each, and
//! the platform lengths. Run it on main and on a branch and compare: equal
//! lines, equal shape. `out` (optional) writes every value for a diff.
//!
//! cargo run --profile fast -p nd_sim --example scale_load_shape -- <save.ron> [out.txt]
use nd_sim::World;
use std::fmt::Write as _;

fn hash(text: &str) -> u64 {
    text.bytes().fold(0xcbf29ce484222325u64, |h, b| (h ^ b as u64).wrapping_mul(0x100000001b3))
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let w = World::read_save(&args[1]).expect("load");
    let mm = |v: f32| (v * 1000.0).round() as i64;
    let mut levels = String::new();
    for (i, n) in w.roads.nodes.iter().enumerate() {
        let z = w.road_z.get(i).copied().unwrap_or(f32::NAN);
        let _ = writeln!(levels, "node {i} level {} z {}", mm(n.level), mm(z));
    }
    let mut flags = String::new();
    let (mut bridges, mut viaducts, mut ramps, mut alive) = (0, 0, 0, 0);
    for (sid, s) in w.roads.alive_segments() {
        alive += 1;
        bridges += s.bridge as usize;
        viaducts += s.viaduct as usize;
        ramps += s.ramp as usize;
        let _ = writeln!(flags, "seg {} {}-{} bridge {} viaduct {} tunnel {} ramp {}", sid.0, s.a.0, s.b.0, s.bridge, s.viaduct, s.tunnel, s.ramp);
    }
    let mut cuts = String::new();
    for u in &w.ground.underpasses {
        let _ = writeln!(cuts, "underpass ({}, {}) over {} under {} cut {} x {}", mm(u.at.x), mm(u.at.y), mm(u.over_z), mm(u.under_z), mm(u.cut_half_width), mm(u.cut_half_length));
    }
    let mut ground = String::new();
    let mut samples = 0usize;
    for (sid, _) in w.roads.alive_segments() {
        let (a, b) = w.roads.segment_points(sid);
        let len = a.distance(b);
        let d = (b - a) / len.max(1e-3);
        let n = glam::Vec2::new(-d.y, d.x);
        let steps = (len / 4.0).ceil().max(1.0) as i32;
        for k in 0..=steps {
            let p = a.lerp(b, k as f32 / steps as f32);
            for off in [-12.0f32, -6.0, 0.0, 6.0, 12.0] {
                let q = p + n * off;
                let _ = writeln!(ground, "{} {} {}", mm(q.x), mm(q.y), mm(w.ground_height(q)));
                samples += 1;
            }
        }
    }
    let plats: Vec<String> = w.buildings.values().filter_map(|b| b.rail.as_ref()).map(|l| format!("{:?} {:.1}", l.kind, l.platform[0].distance(l.platform[1]))).collect();
    let lows = w.ground.underpasses.iter().filter(|u| u.over_z - u.under_z < 6.4).count();
    println!("ways: {} nodes, {} alive segments; levels+heights hash {:016x}", w.roads.nodes.len(), alive, hash(&levels));
    println!("flags: bridges {bridges} viaducts {viaducts} ramps {ramps}; hash {:016x}", hash(&flags));
    println!("underpasses: {} ({} under 6.4 m of level difference); hash {:016x}", w.ground.underpasses.len(), lows, hash(&cuts));
    println!("built ground: {samples} samples; hash {:016x}", hash(&ground));
    println!("platforms: {plats:?}");
    if std::env::var("ND_FULL").is_ok() {
        let full: Vec<u32> = w.roads.alive_segments().filter(|(_, s)| s.full_headroom).map(|(id, _)| id.0).collect();
        println!("full headroom: {} {:?}", full.len(), &full[..full.len().min(20)]);
    }
    if let Some(out) = args.get(2) {
        std::fs::write(out, format!("{levels}{flags}{cuts}{ground}")).expect("write");
    }
}
