//! [r19-ramp] Roads, parcels and lots around a point in a save, to see what
//! a highway ramp did to a street's zoning. `ramp_zone_probe <save> x y r`.
//! Not part of the game.
use glam::Vec2;
use nd_sim::World;

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let w = World::read_save(&a[1]).expect("load");
    let c = Vec2::new(a[2].parse().unwrap(), a[3].parse().unwrap());
    let r: f32 = a.get(4).and_then(|s| s.parse().ok()).unwrap_or(150.0);
    println!("day {} segments near ({:.0},{:.0}) r {r}:", w.clock.day(), c.x, c.y);
    for (sid, s) in w.roads.alive_segments() {
        let (p0, p1) = w.roads.segment_points(sid);
        let t = ((c - p0).dot(p1 - p0) / (p1 - p0).length_squared().max(1e-6)).clamp(0.0, 1.0); let d = c.distance(p0 + (p1 - p0) * t);
        if d > r { continue; }
        let st = w.streets.of(sid).map(|s| format!("{} {:?}", s.name, s.class)).unwrap_or_default();
        println!("  {:?} [{st}] {:?} fwd {} bwd {} ramp {} car_only {:?} motorway {} bridge {} viaduct {} tunnel {} spans {} a {:?}({:.0},{:.0}) lvl {:.1} deg {} b {:?}({:.0},{:.0}) lvl {:.1} deg {}",
            sid, s.kind, s.lanes_fwd, s.lanes_bwd, s.ramp, s.car_only, s.is_motorway(), s.bridge, s.viaduct, s.tunnel, w.roads.spans_lots(sid),
            s.a, p0.x, p0.y, w.roads.node(s.a).level, w.roads.node(s.a).segments.len(), s.b, p1.x, p1.y, w.roads.node(s.b).level, w.roads.node(s.b).segments.len());
    }
    let near = |p: Vec2| p.distance(c) < r;
    let pa: Vec<_> = w.parcels.parcels.iter().filter(|p| near(p.center)).collect();
    println!("parcels near: {} (street frontage {})", pa.len(), pa.iter().filter(|p| p.street_frontage).count());
    let mut by = std::collections::BTreeMap::new();
    for (_, l) in w.lots.iter() {
        if near(l.center) {
            *by.entry(format!("{:?} landlocked {} built {}", l.land_use, l.landlocked, l.building.is_some())).or_insert(0) += 1;
        }
    }
    println!("lots near: {by:?}");
    let z = w.zones.iter().filter(|(_, z)| z.polygon.iter().any(|&p| near(p))).count();
    println!("zones touching: {z}");
}
