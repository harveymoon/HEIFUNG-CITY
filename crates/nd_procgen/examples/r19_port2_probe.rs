//! [r19-port2] One day of a save for the freight port work: population,
//! treasury, deals, the most boxes at a port in any hour (and its room),
//! lorries on the road (peak and end), lorries standing in depot bays,
//! vehicles stuck still for 2 h or more, lorries that left town or went
//! off the road at their yard. Not part of the game.
//!
//! `cargo run --profile fast -p nd_procgen --example r19_port2_probe -- <save.ron> [hours=24]`
use nd_minds::{HybridMind, MockBackend};
use nd_sim::containers::Where;
use nd_sim::{CarId, World};
use std::collections::HashMap;

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let path = args.get(1).expect("save path");
    let hours: u64 = args.get(2).and_then(|s| s.parse().ok()).unwrap_or(24);
    // The game's yard layouts (stack room, depot bays).
    nd_procgen::install_sim_hooks();
    let mut w = World::from_save_bytes(&std::fs::read(path).expect("read save")).expect("load");
    let mut minds = HybridMind::new(Box::new(MockBackend::default()));
    let start = w.clock.tick;
    println!("loaded: day {} pop {} treasury {:.0}", w.clock.day(), w.citizens.len(), w.economy.treasury);
    let ports: Vec<nd_sim::BuildingId> = w.ports.ports.values().filter(|p| p.kind == nd_sim::ports::PortKind::ShippingPort).filter_map(|p| p.building).collect();
    let mut max_fill = 0usize;
    let mut lorries_peak = 0usize;
    let mut bay_peak = 0usize;
    let mut deals = 0u64;
    let mut still: HashMap<CarId, (nd_sim::Vec2, u64)> = HashMap::new();
    let t0 = std::time::Instant::now();
    let mut ms: Vec<f32> = Vec::new();
    while w.clock.tick < start + hours * 60 {
        let t = std::time::Instant::now();
        w.tick(&mut minds);
        ms.push(t.elapsed().as_secs_f32() * 1000.0);
        let tick = w.clock.tick;
        if w.clock.minute_of_day() == 1439 {
            deals += w.economy.market.deals_today as u64;
        }
        if tick % 10 == 0 {
            for (id, c) in w.traffic.cars.iter() {
                let e = still.entry(id).or_insert((c.pos, tick));
                if c.pos.distance(e.0) > 1.0 || c.bay {
                    *e = (c.pos, tick);
                }
            }
            still.retain(|id, _| w.traffic.cars.contains_key(*id));
            let lorries = w.traffic.cars.values().filter(|c| c.cargo.is_some() && !c.bay).count();
            lorries_peak = lorries_peak.max(lorries);
            let in_bays = w.traffic.cars.values().filter(|c| c.bay).count();
            bay_peak = bay_peak.max(in_bays);
        }
        if tick % 60 == 0 {
            for p in &ports {
                let n = w.containers.boxes.values().filter(|r| matches!(r.at, Where::Stored(x) | Where::Lifting(x) if x == *p)).count();
                max_fill = max_fill.max(n);
            }
        }
    }
    let tick = w.clock.tick;
    let stuck = still.values().filter(|(_, t)| tick - t >= 120).count();
    let lorries = w.traffic.cars.values().filter(|c| c.cargo.is_some() && !c.bay).count();
    let in_bays = w.traffic.cars.values().filter(|c| c.bay).count();
    let room: Vec<usize> = ports.iter().map(|p| w.box_capacity(*p, nd_sim::world::DepotKind::Port)).collect();
    let notes = |s: &str| w.containers.lorry_notes.values().filter(|n| n.1.contains(s)).count();
    ms.sort_by(|a, b| a.total_cmp(b));
    let mean = ms.iter().sum::<f32>() / ms.len().max(1) as f32;
    println!(
        "end: day {} pop {} treasury {:.0} deals {} | max port fill {} (room {:?}) | lorries on road {} (peak {}) | in depot bays {} (peak {}) | stuck>=2h {} | notes: left town {} back in yard {} parked {} | tick mean {:.1} ms p99 {:.1} | {:.0}s",
        w.clock.day(),
        w.citizens.len(),
        w.economy.treasury,
        deals,
        max_fill,
        room,
        lorries,
        lorries_peak,
        in_bays,
        bay_peak,
        stuck,
        notes("left town"),
        notes("back in the yard"),
        notes("parked"),
        mean,
        ms[((ms.len() as f32 - 1.0) * 0.99) as usize],
        t0.elapsed().as_secs_f32()
    );
    // Yesterday's ledger rows (the day just run), biggest first.
    let mut rows: Vec<(f32, &str)> = nd_sim::economy::Flow::ALL.iter().enumerate().map(|(k, f)| (w.economy.ledger.yesterday[k], f.label())).filter(|r| r.0.abs() > 1.0).collect();
    rows.sort_by(|a, b| b.0.abs().total_cmp(&a.0.abs()));
    println!("  ledger yesterday: {}", rows.iter().map(|(v, l)| format!("{l} {v:.0}")).collect::<Vec<_>>().join(", "));
    // The vehicles still 2 h or more: what and where.
    let mut stuck_rows: Vec<String> = still.iter().filter(|(_, (_, t))| tick - t >= 120).filter_map(|(id, _)| w.traffic.cars.get(*id).map(|c| format!("{:?} at ({:.0},{:.0}) cargo {} hold {:.0} bay {} status {:?} note {:?}", c.model.body, c.pos.x, c.pos.y, c.cargo.is_some(), c.hold, c.bay, w.lorry_status(*id), w.lorry_note(*id)))).collect();
    stuck_rows.sort();
    for r in stuck_rows.iter().take(40) {
        println!("  stuck: {r}");
    }
    for (d, y) in &w.containers.depots {
        let name = w.buildings.get(*d).map(|b| b.name.clone()).unwrap_or_default();
        println!("  depot {name} ({:?}): bays {}/{} queue {}", w.box_depot(*d), y.bays.iter().flatten().count(), y.bays.len(), y.queue.len());
    }
}
