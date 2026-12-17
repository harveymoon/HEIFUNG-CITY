//! Where the hunts for a parking space end and how long they take:
//! `r39_hunt_probe <save> [hours]`.
use nd_minds::{HybridMind, MockBackend};
use nd_sim::traffic::CarId;
use nd_sim::{vehicle::Errand, VehicleId};
use nd_sim::World;
use std::collections::{BTreeMap, HashMap};

struct Hunt {
    vid: VehicleId,
    since: u64,
    home: bool,
    legs: Vec<&'static str>,
    moved: f32,
    still: u64,
    last: nd_sim::Vec2,
    target: nd_sim::Vec2,
}

fn main() {
    let mut a = std::env::args().skip(1);
    let path = a.next().expect("save");
    let hours: u64 = a.next().and_then(|h| h.parse().ok()).unwrap_or(24);
    let mut w = World::read_save(&path).expect("loads");
    let mut minds = HybridMind::new(Box::new(MockBackend::default()));
    let mut on: HashMap<CarId, Hunt> = HashMap::new();
    let mut by: BTreeMap<(String, bool), (u64, u64, f64, u64)> = BTreeMap::new();
    let mut long: Vec<(u64, String)> = Vec::new();
    for _ in 0..hours * 60 {
        w.tick(&mut minds);
        w.drain_events();
        let now = w.clock.tick;
        for (id, c) in w.traffic.cars.iter() {
            let leg = match c.errand {
                Errand::Search { .. } => "circle",
                Errand::ToKerb => "to curb",
                Errand::ToLot(_) if c.drive.hunt_since > 0 => "to lot",
                _ => continue,
            };
            let Some(vid) = c.owned else { continue };
            let d = w.citizens.get(c.citizen);
            let to = match d.map(|d| &d.activity) {
                Some(nd_sim::citizens::Activity::Driving { to: Some(b), .. }) => Some(*b),
                _ => None,
            };
            let h = on.entry(id).or_insert_with(|| Hunt { vid, since: now, home: to.is_some() && d.is_some_and(|d| d.home == to), legs: vec![], moved: 0.0, still: 0, last: c.pos, target: to.and_then(|b| w.building_entrance(b)).unwrap_or(c.pos) });
            if h.legs.last() != Some(&leg) {
                h.legs.push(leg);
            }
            let step = h.last.distance(c.pos);
            h.moved += step;
            h.still += (step < 2.0) as u64;
            h.last = c.pos;
        }
        let done: Vec<CarId> = on.keys().copied().filter(|id| !w.traffic.cars.get(*id).is_some_and(|c| matches!(c.errand, Errand::Search { .. } | Errand::ToKerb | Errand::ToLot(_)))).collect();
        for id in done {
            let h = on.remove(&id).unwrap();
            let spot = w.vehicles.cars.get(h.vid).and_then(|c| c.spot().copied());
            let kind = spot.map_or("no spot".to_string(), |s| format!("{:?}", s.kind));
            let t = now - h.since;
            let e = by.entry((format!("{kind} via {}", h.legs.last().unwrap()), h.home)).or_default();
            e.0 += 1;
            e.1 += t;
            e.2 += h.moved as f64;
            e.3 += h.still;
            let walk = spot.map_or(0.0, |s| s.pos.distance(h.target));
            long.push((t, format!("{t} min, still {} min, {:.0} m, {:?} -> {kind} {:.0} m from the door, home {}, target ({:.0},{:.0}), ended {:02}:{:02}", h.still, h.moved, h.legs, walk, h.home, h.target.x, h.target.y, now / 60 % 24, now % 60)));
        }
    }
    println!("{path}: {} hunts still on", on.len());
    for ((k, home), (n, t, m, still)) in &by {
        println!("  {k:28} home {home:5}: {n:5} hunts, {:6.1} min each (standing {:5.1}), {:6.0} m", *t as f64 / *n as f64, *still as f64 / *n as f64, m / *n as f64);
    }
    let total: u64 = by.values().map(|v| v.1).sum();
    long.sort_by(|a, b| b.0.cmp(&a.0));
    let top: u64 = long.iter().take(long.len() / 10).map(|l| l.0).sum();
    println!("  total {total} min in {} hunts; longest tenth {top} min", long.len());
    for (_, l) in long.iter().take(40) {
        println!("    {l}");
    }
}
