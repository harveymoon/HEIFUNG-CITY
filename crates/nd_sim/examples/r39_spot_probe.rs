//! [r39-cars] What each vehicle near a point does and waits for, every
//! `step` minutes: `r39_spot_probe <save> <x> <y> <radius> <from min> <to min> <step>`.
//! Not part of the game.
use nd_minds::{HybridMind, MockBackend};
use nd_sim::{Vec2, World};

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let n = |i: usize| a[i].parse::<f32>().unwrap();
    let (at, r) = (Vec2::new(n(2), n(3)), n(4));
    let (from, to, step) = (n(5) as u64, n(6) as u64, n(7) as u64);
    let mut w = World::read_save(&a[1]).expect("load");
    let mut minds = HybridMind::new(Box::new(MockBackend::default()));
    for k in 0..to {
        w.tick(&mut minds);
        w.drain_events();
        if k < from || k % step != 0 {
            continue;
        }
        println!("{:02}:{:02}", w.clock.tick / 60 % 24, w.clock.tick % 60);
        let t = &w.traffic;
        for (id, c) in t.cars.iter().filter(|(_, c)| !c.bay && c.pos.distance(at) < r) {
            let lanes: Vec<String> = c.route.iter().skip(c.idx).take(6).map(|&l| {
                let x = &t.net.lanes[l as usize];
                format!("{l}{}[{:.0}m {}]", if x.is_connector() { "c" } else { "" }, x.length, x.cars.len())
            }).collect();
            println!(
                "  {id:?} {:?} {:.0} m at ({:.0},{:.0}) lane {} s {:.1} v {:.1} stalled {:.0} {:?} {:?} by {:?} entering {} -> {}",
                c.model.body, c.length(), c.pos.x, c.pos.y, c.route[c.idx], c.s, c.v, c.stalled, c.wait, t.stop_reason(id), c.blocked_by, c.entering, lanes.join(" ")
            );
        }
    }
}
