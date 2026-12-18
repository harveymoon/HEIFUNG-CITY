//! [r40-hunt] Plays a saved city and prints what a few chosen things are
//! doing every few minutes: buildings (`b:49v1`), people (`c:11836v3`),
//! service units (`u:10v1`) and vehicles (`v:1691v39`). Not part of the game.
//!
//! `cargo run --profile fast -p nd_sim --features probes --example r40_watch_probe -- <save.ron> <ticks> <every> <ids>...`
use nd_minds::{HybridMind, MockBackend};
use nd_sim::World;
use slotmap::KeyData;

fn key<K: From<KeyData>>(s: &str) -> K {
    let (i, v) = s.split_once('v').expect("id like 49v1");
    let (i, v): (u64, u64) = (i.parse().unwrap(), v.parse().unwrap());
    K::from(KeyData::from_ffi((v << 32) | i))
}

fn line(w: &World, id: &str) -> String {
    let (kind, k) = id.split_once(':').unwrap();
    let p = |v: nd_sim::Vec2| format!("({:.0},{:.0})", v.x, v.y);
    match kind {
        "b" => {
            let Some(b) = w.buildings.get(key::<nd_sim::buildings::BuildingId>(k)) else { return "gone".into() };
            let bid = key::<nd_sim::buildings::BuildingId>(k);
            let cars_here = w.citizens.values().filter(|c| c.parked_at == Some(bid)).count();
            format!(
                "{} bays {}/{} jobs {} workers {} floors {} cond {:.2} constr {} demol {} tenants {} visitors {} owners parked here {}",
                b.name,
                b.parking_used,
                b.parking_capacity,
                b.jobs,
                b.workers.len(),
                b.floors,
                b.condition,
                b.construction.is_some(),
                b.demolition.is_some(),
                b.units.len(),
                b.visitors,
                cars_here
            )
        }
        "c" => {
            let Some(c) = w.citizens.get(key::<nd_sim::citizens::CitizenId>(k)) else { return "gone".into() };
            let a = format!("{:?}", c.activity);
            format!("{} at {} inside {:?} {}", c.name, p(c.pos), c.inside, a.split("path:").next().unwrap_or(""))
        }
        "u" => {
            let Some(u) = w.services.units.get(key::<nd_sim::services::UnitId>(k)) else { return "gone".into() };
            let car = u.car.and_then(|c| w.traffic.cars.get(c).map(|x| (c, x)));
            format!(
                "{:?} {:?} pos {} until {} car {:?} {} why {:?}",
                u.kind,
                u.state,
                p(u.pos),
                u.patrol_until,
                u.car,
                car.map_or(String::new(), |(_, x)| format!("at {} speed {:.1}", p(x.pos), x.v)),
                car.map(|(_, x)| x.reason)
            )
        }
        "v" => {
            let c = key::<nd_sim::traffic::CarId>(k);
            let Some(x) = w.traffic.cars.get(c) else { return "gone".into() };
            format!("{:?} at {} speed {:.1} why {:?}", w.vehicle_role(c), p(x.pos), x.v, x.reason)
        }
        _ => "?".into(),
    }
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let mut w = World::read_save(&args[1]).expect("load");
    let ticks: u64 = args[2].parse().unwrap();
    let every: u64 = args[3].parse().unwrap();
    let ids = &args[4..];
    let mut minds = HybridMind::new(Box::new(MockBackend::default()));
    let end = w.clock.tick + ticks;
    let mut last: Vec<String> = vec![String::new(); ids.len()];
    while w.clock.tick < end {
        w.tick(&mut minds);
        w.drain_events();
        if !w.clock.tick.is_multiple_of(every) {
            continue;
        }
        for (i, id) in ids.iter().enumerate() {
            let l = line(&w, id);
            if l != last[i] {
                println!("d{} {} {id} {l}", w.clock.day() + 1, w.clock.format_hhmm());
                last[i] = l;
            }
        }
    }
}
