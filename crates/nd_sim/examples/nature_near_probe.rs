//! [r19-nature] Lots near a point on a save: land use, pad, natural relief,
//! walled terrace, nature, the sim's retaining walls on each. Not part of
//! the game.
//!
//! cargo run --profile fast -p nd_sim --example nature_near_probe -- <save.ron> x y r
use glam::Vec2;
use nd_sim::World;

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let w = World::read_save(&args[1]).expect("load");
    let f: Vec<f32> = args[2..5].iter().map(|s| s.parse().unwrap()).collect();
    let (p, r) = (Vec2::new(f[0], f[1]), f[2]);
    for (id, l) in w.lots.iter().filter(|(_, l)| l.center.distance(p) < r) {
        let n = l.polygon.len();
        let (lo, hi) = (0..n).map(|k| w.landscape.height(l.polygon[k])).fold((f32::MAX, f32::MIN), |(a, b), h| (a.min(h), b.max(h)));
        let pad = w.lot_pad(id);
        let walls: Vec<String> = w.ground.retaining.iter().filter(|x| x.lot == id).map(|x| format!("[{:.0},{:.0}->{:.0},{:.0} top {:.1} feet {:.1}/{:.1} back {}]", x.a.x, x.a.y, x.b.x, x.b.y, x.top, x.foot_a, x.foot_b, x.holds_back)).collect();
        println!("lot {:?} ({:.0},{:.0}) {:?} bld {:?} pad {:.1} land {:.1}..{:.1} terraced {} nature {} landlocked {} walls {}", id, l.center.x, l.center.y, l.land_use, l.building.is_some(), pad, lo, hi, nd_sim::landscape::walled_terrace(&w.landscape, l, pad), l.shore.nature, l.landlocked, walls.join(" "));
    }
}
