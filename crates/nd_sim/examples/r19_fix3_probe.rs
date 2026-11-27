//! [r19-fix3] Probes for bug-fix batch 3 on a copy of a save.
//!
//! cargo run --profile fast -p nd_sim --example r19_fix3_probe -- road save.ron <segment id>
//! cargo run --profile fast -p nd_sim --example r19_fix3_probe -- loiter save.ron <hours> [x y]
//! cargo run --profile fast -p nd_sim --example r19_fix3_probe -- pound save.ron <hours>

use nd_sim::citizens::Activity;
use nd_sim::roads::SegmentId;
use nd_sim::{Vec2, World};

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let what = a.get(1).cloned().unwrap_or_default();
    let mut w = World::read_save(&a[2]).expect("load");
    println!("loaded: day {} {:02}:{:02} people {} treasury {:.0}", w.clock.day() + 1, w.clock.hour(), w.clock.minute(), w.citizens.len(), w.economy.treasury);
    match what.as_str() {
        "road" => road(&w, a[3].parse().unwrap()),
        "loiter" => {
            let hours: u64 = a[3].parse().unwrap();
            let at = if a.len() > 5 { Vec2::new(a[4].parse().unwrap(), a[5].parse().unwrap()) } else { Vec2::new(-269.6, 879.3) };
            loiter(&mut w, hours, at)
        }
        "pound" => pound(&mut w, a[3].parse().unwrap()),
        _ => println!("road | loiter | pound"),
    }
}

fn road(w: &World, sid: u32) {
    let sid = SegmentId(sid);
    let s = w.roads.segment(sid);
    let (pa, pb) = w.roads.segment_points(sid);
    println!("segment {:?} {:?} lanes {}+{} a {:?} {pa} b {:?} {pb} hw {:.2} tunnel {} bridge-ish level {:.2}", sid, s.kind, s.lanes_fwd, s.lanes_bwd, s.a, s.b, s.half_width(), s.tunnel, w.roads.segment_level(sid, 0.5));
    println!("node z a {:.2} b {:.2} inner {:?}", w.road_z.get(s.a.0 as usize).copied().unwrap_or(-99.0), w.road_z.get(s.b.0 as usize).copied().unwrap_or(-99.0), w.road_inner.get(sid.0 as usize));
    let d = (pb - pa).normalize_or_zero();
    let side = Vec2::new(-d.y, d.x);
    for k in 0..=10 {
        let t = k as f32 / 10.0;
        let p = pa.lerp(pb, t);
        let road = w.road_height(sid, t);
        let nat = w.landscape.height(p);
        let built = w.ground_height(p);
        let l = w.ground_height(p + side * (s.half_width() + 4.0));
        let r = w.ground_height(p - side * (s.half_width() + 4.0));
        let ln = w.landscape.height(p + side * (s.half_width() + 4.0));
        let rn = w.landscape.height(p - side * (s.half_width() + 4.0));
        println!("t {t:.1} p ({:.1},{:.1}) road {road:.2} natural {nat:.2} built {built:.2} surface {:.2} | beside built L {l:.2} R {r:.2} natural L {ln:.2} R {rn:.2}", p.x, p.y, w.surface_height(p));
    }
    for n in [s.a, s.b] {
        let segs: Vec<String> = w.roads.node(n).segments.iter().map(|x| format!("{}:{:?}", x.0, w.roads.segment(*x).kind)).collect();
        println!("node {:?} at {} segs {:?}", n, w.roads.node(n).pos, segs);
    }
}

fn loiter(w: &mut World, hours: u64, at: Vec2) {
    let mut minds = nd_minds::RuleBasedMind::default();
    let end = w.clock.tick + hours * 60;
    let (mut samples, mut in_road_sum, mut stacked_sum, mut near_sum, mut near_max) = (0u64, 0u64, 0u64, 0u64, 0usize);
    while w.clock.tick < end {
        w.tick(&mut minds);
        if w.clock.tick % 10 != 3 {
            continue;
        }
        samples += 1;
        let idle: Vec<Vec2> = w.citizens.values().filter(|c| c.inside.is_none() && matches!(c.activity, Activity::Idle)).map(|c| c.pos).collect();
        in_road_sum += idle.iter().filter(|p| w.in_carriageway(**p)).count() as u64;
        let mut stacked = 0;
        for i in 0..idle.len() {
            if idle[..i].iter().any(|q| q.distance(idle[i]) < 0.25) {
                stacked += 1;
            }
        }
        stacked_sum += stacked;
        let near = idle.iter().filter(|p| p.distance(at) < 15.0).count();
        near_sum += near as u64;
        near_max = near_max.max(near);
        if w.clock.tick % 60 == 3 {
            let in_road: Vec<Vec2> = idle.iter().copied().filter(|p| w.in_carriageway(*p)).collect();
            println!("day {} {:02}:00 pop {} idle outdoors {} in a carriageway {} stacked {} within 15 m of spot {} | sample {:?}", w.clock.day() + 1, w.clock.hour(), w.citizens.len(), idle.len(), in_road.len(), stacked, near, in_road.iter().take(4).collect::<Vec<_>>());
        }
    }
    println!(
        "SUMMARY {} samples: mean idle in a carriageway {:.2}, mean stacked {:.2}, mean within 15 m of spot {:.2}, max {} | pop {} treasury {:.0}",
        samples,
        in_road_sum as f32 / samples.max(1) as f32,
        stacked_sum as f32 / samples.max(1) as f32,
        near_sum as f32 / samples.max(1) as f32,
        near_max,
        w.citizens.len(),
        w.economy.treasury
    );
}

fn pound(w: &mut World, hours: u64) {
    let mut minds = nd_minds::RuleBasedMind::default();
    let count = |w: &World| w.vehicles.cars.values().filter(|c| c.spot().is_some_and(|s| s.kind == nd_sim::ParkKind::Pound)).count();
    println!("in the pound at the start: {}", count(w));
    let end = w.clock.tick + hours * 60;
    while w.clock.tick < end {
        w.tick(&mut minds);
        if w.clock.tick % 360 == 0 {
            let s = &w.enforcement.stats;
            println!("day {} {:02}:00 pop {} treasury {:.0} in pound {} sold by owner total {} auctioned total {} released total {}", w.clock.day() + 1, w.clock.hour(), w.citizens.len(), w.economy.treasury, count(w), s.pound_sales_total, s.auctioned_total, s.released_total);
        }
    }
}
