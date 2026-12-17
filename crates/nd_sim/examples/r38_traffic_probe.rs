//! [r38-traffic] A day of traffic in numbers, for comparing two builds:
//! private drives (how many, kilometres and clock minutes each), the hunt
//! for parking and where cars parked, standing vehicles and the longest
//! queues sampled every ten minutes, people, treasury and tick times; and
//! the city's parking: spaces by kind of building. Not part of the game.
//!
//! cargo run --profile fast -p nd_sim --features probes --example r38_traffic_probe -- save.ron [hours]
use nd_minds::{HybridMind, MockBackend};
use nd_sim::traffic::CarId;
use nd_sim::World;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::time::Instant;

fn q(v: &mut [f32], f: f32) -> f32 {
    if v.is_empty() {
        return 0.0;
    }
    v.sort_by(f32::total_cmp);
    v[((v.len() - 1) as f32 * f).round() as usize]
}

fn mean(v: &[f32]) -> f32 {
    v.iter().sum::<f32>() / v.len().max(1) as f32
}

fn spaces(w: &World) {
    let mut by: BTreeMap<String, (u32, u32, u32)> = BTreeMap::new();
    for (id, b) in w.buildings.iter().filter(|(_, b)| b.parking_capacity > 0) {
        let key = if b.is_parking() {
            let own = if w.vehicles.city_lots.contains_key(&id) { "city" } else { "private" };
            format!("{own} {}", if b.floors == 0 { "lot" } else { "decks" })
        } else if let Some(f) = b.plot.form {
            format!("form {f:?}")
        } else {
            format!("{:?}", b.land_use)
        };
        let e = by.entry(key).or_default();
        e.0 += 1;
        e.1 += b.parking_capacity as u32;
        e.2 += b.parking_used as u32;
    }
    for (k, (n, cap, used)) in by {
        println!("  spaces {k}: {n} buildings, {cap} spaces, {used} used");
    }
    for (id, b) in w.buildings.iter().filter(|(_, b)| b.plot.form.is_some_and(|f| f.is_mall())) {
        println!("  mall {id:?} {:?} at {:?}: open {}, {} spaces, {} used", b.plot.form, w.lots.get(b.lot).map(|l| l.center), b.operating(), b.parking_capacity, b.parking_used);
    }
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let hours: u64 = args.get(2).and_then(|s| s.parse().ok()).unwrap_or(24);
    let mut w = World::read_save(&args[1]).expect("load");
    let mut minds = HybridMind::new(Box::new(MockBackend::default()));
    println!("{}: day {} people {} treasury {:.0} vehicles {}", args[1], w.clock.day(), w.citizens.len(), w.economy.treasury, w.traffic.cars.len());
    spaces(&w);
    // Each private drive under way: metres and ticks so far; only those
    // seen setting off count.
    let mut on: HashMap<CarId, (f32, u32)> = HashMap::new();
    let at_start: HashSet<CarId> = w.traffic.cars.keys().collect();
    let (mut km, mut min) = (Vec::new(), Vec::new());
    let (mut parked, mut last_parked) = ([0u64; 4], w.vehicles.stats.parked_today);
    let (mut circled, mut last_circled) = (0u64, w.vehicles.stats.circled_today);
    let (mut search, mut last_search) = (0f64, w.vehicles.stats.search_seconds_today);
    let (mut standing, mut long, mut queue, mut on_road) = (Vec::new(), Vec::new(), Vec::new(), Vec::new());
    let mut times = Vec::new();
    // Redraws asked for: of malls, and of any building.
    let (mut mall_redraws, mut redraws) = (0u64, 0u64);
    for t in 0..hours * 60 {
        let t0 = Instant::now();
        w.tick(&mut minds);
        times.push(t0.elapsed().as_secs_f32() * 1000.0);
        for e in w.drain_events() {
            if let nd_sim::SimEvent::BuildingChanged(b) = e {
                redraws += 1;
                mall_redraws += w.buildings.get(b).is_some_and(|b| b.plot.form.is_some_and(|f| f.is_mall())) as u64;
            }
        }
        let mut now: HashMap<CarId, (f32, u32)> = HashMap::with_capacity(on.len());
        for (id, c) in w.traffic.cars.iter().filter(|(id, c)| c.owned.is_some() && w.citizens.contains_key(c.citizen) && !at_start.contains(id)) {
            let (d, n) = on.remove(&id).unwrap_or_default();
            now.insert(id, (d + c.prev_pos.distance(c.pos), n + 1));
        }
        for (_, (d, n)) in on.drain() {
            km.push(d / 1000.0);
            min.push(n as f32);
        }
        on = now;
        let s = &w.vehicles.stats;
        for k in 0..4 {
            let (a, b) = (s.parked_today[k] as u64, last_parked[k] as u64);
            parked[k] += if a >= b { a - b } else { a };
        }
        last_parked = s.parked_today;
        circled += if s.circled_today >= last_circled { (s.circled_today - last_circled) as u64 } else { s.circled_today as u64 };
        last_circled = s.circled_today;
        search += if s.search_seconds_today >= last_search { (s.search_seconds_today - last_search) as f64 } else { s.search_seconds_today as f64 };
        last_search = s.search_seconds_today;
        if t % 10 == 9 {
            let tr = &w.traffic;
            let still: Vec<CarId> = tr.cars.iter().filter(|(_, c)| c.v < 0.5 && c.stalled > 60.0).map(|(id, _)| id).collect();
            on_road.push(tr.cars.len() as f32);
            standing.push(still.len() as f32);
            long.push(tr.cars.values().filter(|c| c.v < 0.5 && c.stalled > 480.0).count() as f32);
            queue.push(still.iter().map(|&id| tr.jam_chain(id).cars.len()).max().unwrap_or(0) as f32);
        }
    }
    println!("  private drives {}: km mean {:.3} median {:.3} p90 {:.3}; clock min mean {:.2} median {:.0} p90 {:.0}", km.len(), mean(&km), q(&mut km.clone(), 0.5), q(&mut km.clone(), 0.9), mean(&min), q(&mut min.clone(), 0.5), q(&mut min.clone(), 0.9));
    println!("  parked [own, lot, kerb, overflow] {parked:?}; circled {circled}; hunt {:.1} clock min a parked car", search / w.config.traffic_seconds_per_tick as f64 / parked.iter().sum::<u64>().max(1) as f64);
    println!("  vehicles mean {:.0}; standing > 60 s mean {:.1} max {:.0}; > 480 s mean {:.1} max {:.0}; longest queue mean {:.1} max {:.0}", mean(&on_road), mean(&standing), q(&mut standing, 1.0), mean(&long), q(&mut long, 1.0), mean(&queue), q(&mut queue, 1.0));
    println!("  building redraws {redraws}, of malls {mall_redraws}");
    spaces(&w);
    println!("  after {hours} h: people {} treasury {:.0}; tick mean {:.2} p95 {:.1} max {:.1} ms", w.citizens.len(), w.economy.treasury, mean(&times), q(&mut times.clone(), 0.95), q(&mut times, 1.0));
}
