//! [r25-realmin] The big ships out on the water, hour by hour: each one's
//! kind, port, where it is on its path, how far it moved in the hour and
//! whether it lies at anchor, from day `FROM` (default the load day + 4)
//! for `days`. For seeing why the ferries stop (every dispatch waits while
//! `ports::MAX_SHIPS` big ships are out).
//! `cargo run --profile fast -p nd_sim --example r25_realmin_ships -- <save.ron> [days] [from_day]`

use nd_minds::RuleBasedMind;
use nd_sim::World;
use std::collections::BTreeMap;

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let days: u64 = args.get(2).and_then(|s| s.parse().ok()).unwrap_or(7);
    let mut w = World::from_save_bytes(&std::fs::read(&args[1]).unwrap()).expect("load");
    let from: u64 = args.get(3).and_then(|s| s.parse().ok()).unwrap_or(w.clock.day() + 4);
    let end = w.clock.day() + days;
    let mut m = RuleBasedMind::default();
    let name = |w: &World, b: nd_sim::BuildingId| w.buildings.get(b).map_or_else(|| format!("{b:?} gone"), |x| x.name.clone());
    let mut last_s: BTreeMap<String, f32> = BTreeMap::new();
    while w.clock.day() < end {
        w.tick(&mut m);
        w.events.clear();
        let min = w.clock.minute_of_day();
        let every = if w.clock.day() >= from { 60 } else { 360 };
        if min % every != 0 {
            continue;
        }
        let big: Vec<_> = w.ports.ships.iter().filter(|(_, s)| s.kind.is_big()).collect();
        println!("day {} {:02}:00 ships {} big {} anchored {} crane-held {} inbound loads {}", w.clock.day(), min / 60, w.ports.ships.len(), big.len(), w.ports.anchored.len(), w.ports.crane_held.len(), w.ports.inbound.len());
        if w.clock.day() < from {
            continue;
        }
        for (id, s) in big {
            let len = nd_sim::geom::path_length(&s.path);
            let key = format!("{id:?}");
            let moved = last_s.get(&key).map(|p| s.s - p);
            last_s.insert(key.clone(), s.s);
            println!(
                "   {key} {:?} port {} to {} remote {:?} s {:.0}/{:.0} (berth {:.0}) moved {} speed {:.2} dwell {} docked {} home {} anchored {:?} pax {} riders {} cars {} cargo {} at {:?}",
                s.kind,
                name(&w, s.port),
                s.to.map_or("-".to_string(), |b| name(&w, b)),
                s.remote,
                s.s,
                len,
                s.berth_s,
                moved.map_or("new".to_string(), |d| format!("{d:.0}")),
                s.speed,
                s.dwell,
                s.docked,
                s.home,
                w.ports.anchored.get(&id),
                s.passengers,
                s.riders.len(),
                s.cars,
                s.cargo.len(),
                s.pose().0,
            );
        }
    }
}
