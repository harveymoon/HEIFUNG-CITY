//! [r40-parking] Why one plot is not taken for parking: the parking
//! businesses near it (with when they were built) and its plan. Not part of
//! the game. `r40_site_diag save.ron x y at_x at_y`
use nd_sim::{Vec2, World};
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let n = |i: usize| a[i].parse::<f32>().unwrap();
    let mut w = World::read_save(&a[1]).expect("load");
    let hours: u64 = a.get(6).and_then(|h| h.parse().ok()).unwrap_or(0);
    let mut minds = nd_minds::HybridMind::new(Box::new(nd_minds::MockBackend::default()));
    for _ in 0..hours * 60 {
        w.tick(&mut minds);
        w.drain_events();
    }
    let p = Vec2::new(n(2), n(3));
    let at = Vec2::new(n(4), n(5));
    let (id, l) = w.lots.iter().filter(|(_, l)| l.building.is_none() || hours == 0).min_by(|x, y| x.1.center.distance(p).total_cmp(&y.1.center.distance(p))).unwrap();
    println!("lot {id:?} at {:?} building {:?} landlocked {} use {:?} area {:.0} plan {:?}/{:?} deck {:?}", l.center, l.building, l.landlocked, l.land_use, l.area(), w.parking_plan(id, false), w.parking_plan(id, true), w.deck_cap(id));
    for (b, x) in w.buildings.iter().filter(|(_, x)| x.is_parking()) {
        let c = w.lots.get(x.lot).map_or(Vec2::ZERO, |l| l.center);
        if c.distance(p) < 160.0 || c.distance(at) < 160.0 {
            println!("  parking {b:?} at {c:?}: {:.0} m from the plot, {:.0} m from the spot, built {} (now {}), private {}", c.distance(p), c.distance(at), x.built_tick, w.clock.tick, w.vehicles.market.is_private(b));
        }
    }
    let vacant = vec![id];
    println!("site for spot: calm {:?} pressed {:?}", w.parking_site_near(at, &vacant, false), w.parking_site_near(at, &vacant, true));
}
