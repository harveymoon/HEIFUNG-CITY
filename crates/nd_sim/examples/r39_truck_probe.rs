//! [r39-cars] Vehicles standing at the curb: how long each stands in one
//! place, what it is doing there and what it waits for. And vehicles drawn
//! over each other in a line. Not part of the game.
//!
//! cargo run --profile fast -p nd_sim --features probes --example r39_truck_probe -- save.ron [hours]
use nd_minds::{HybridMind, MockBackend};
use nd_sim::traffic::CarId;
use nd_sim::World;
use std::collections::HashMap;

/// Pairs of vehicles whose drawn bodies overlap (by the length each is
/// drawn at), both standing: (pairs, of them both at the curb).
fn overlaps(w: &World) -> Vec<(CarId, CarId, f32)> {
    let t = &w.traffic;
    let mut by: HashMap<u32, Vec<CarId>> = HashMap::new();
    for (id, c) in t.cars.iter().filter(|(_, c)| !c.bay && !c.in_stunt() && !c.crashed()) {
        by.entry(c.route[c.idx]).or_default().push(id);
    }
    let mut out = Vec::new();
    for v in by.values() {
        for (i, &a) in v.iter().enumerate() {
            for &b in &v[i + 1..] {
                let (x, y) = (&t.cars[a], &t.cars[b]);
                if (x.lateral - y.lateral).abs() > 1.5 || x.entering != y.entering {
                    continue;
                }
                let (f, r) = if x.s > y.s { (x, y) } else { (y, x) };
                let over = r.s - (f.s - nd_sim::vehicle::model_length(&f.model));
                if over > 0.3 {
                    out.push((a, b, over));
                }
            }
        }
    }
    out
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let hours: u64 = args.get(2).and_then(|s| s.parse().ok()).unwrap_or(24);
    let mut w = World::read_save(&args[1]).expect("load");
    let mut minds = HybridMind::new(Box::new(MockBackend::default()));
    // Where each vehicle has stood, since when.
    let mut stood: HashMap<CarId, (glam::Vec2, u64)> = HashMap::new();
    let mut told: std::collections::HashSet<CarId> = Default::default();
    let (mut pairs, mut samples) = (0usize, 0usize);
    let mut seen: std::collections::BTreeMap<String, (usize, f32)> = Default::default();
    let mut at: HashMap<(i32, i32), (usize, String)> = Default::default();
    for t in 0..hours * 60 {
        w.tick(&mut minds);
        w.drain_events();
        let tick = w.clock.tick;
        stood.retain(|id, _| w.traffic.cars.contains_key(*id));
        for (id, c) in w.traffic.cars.iter() {
            let e = stood.entry(id).or_insert((c.pos, tick));
            if e.0.distance(c.pos) > 2.0 {
                *e = (c.pos, tick);
            }
            let long = tick - e.1;
            if long >= 120 && told.insert(id) {
                let r = w.traffic.stop_reason(id);
                println!(
                    "{:02}:{:02} {id:?} {:?} stood {long} min at ({:.0},{:.0}): {:?} hold {:.0} s entering {} bay {} stalled {:.0} cargo {:?} errand {:?} role {:?} route {}/{} net end {:.0}/{:.0}",
                    w.clock.hour(), w.clock.minute_of_day() % 60, c.model.body, c.pos.x, c.pos.y, r, c.hold, c.entering, c.bay, c.stalled,
                    c.cargo.map(|g| (g.from, g.to, g.resource, g.amount)), c.errand, c.role, c.idx, c.route.len(), c.s, c.s_end
                );
                if let Some(l) = w.lorry_note(id) {
                    println!("      {l}");
                }
            }
        }
        // The depots with a queue at the gate: what each bay's truck waits for.
        if t % 180 == 179 {
            for (d, y) in w.containers.depots.iter().filter(|(_, y)| !y.queue.is_empty()) {
                println!("{:02}:{:02} depot {d:?} {}: {} bays, {} queued, {} parks, crane {:?}, {} moves", w.clock.hour(), w.clock.minute_of_day() % 60, w.buildings.get(*d).map_or("", |b| b.name.as_str()), y.bays.len(), y.queue.len(), y.parks.len(), y.crane.map(|c| c.onto_truck), y.moves);
                for c in y.bays.iter().flatten().chain(y.queue.iter()).chain(y.parks.iter().flatten()) {
                    let j = w.containers.lorries.get(c);
                    println!("      {c:?} here {} min, {:?}; take {:?} cargo {:?} round {}", j.map_or(0, |j| tick.saturating_sub(j.since)), w.lorry_status(*c), j.map(|j| j.take.len()), j.and_then(|j| j.cargo).map(|g| (g.resource, g.amount)), j.is_some_and(|j| j.round.is_some()));
                }
            }
        }
        if t % 10 == 9 {
            samples += 1;
            for (a, b, over) in overlaps(&w) {
                pairs += 1;
                let (x, y) = (&w.traffic.cars[a], &w.traffic.cars[b]);
                let mut k = [format!("{:?}", x.model.body), format!("{:?}", y.model.body)];
                k.sort();
                let kind = if x.entering { "curb" } else { "lane" };
                let truck = |c: &nd_sim::traffic::Car| c.model.body.is_truck() && c.owned.is_none();
                if x.entering && truck(x) && truck(y) {
                    let e = at.entry(((x.pos.x / 20.0).round() as i32 * 20, (x.pos.y / 20.0).round() as i32 * 20)).or_insert((0usize, String::new()));
                    e.0 += 1;
                    e.1 = format!("{:?} s {:.0} hold {:.0} {:?} / {:?} s {:.0} hold {:.0} {:?}, lane {:.0} m", w.lorry_status(a), x.s, x.hold, w.traffic.stop_reason(a), w.lorry_status(b), y.s, y.hold, w.traffic.stop_reason(b), w.traffic.net.lanes[x.route[x.idx] as usize].length);
                }
                let e = seen.entry(format!("{kind} {} / {}", k[0], k[1])).or_default();
                e.0 += 1;
                e.1 = e.1.max(over);
            }
        }
    }
    println!("{}: {} vehicles stood over 2 h; overlapping pairs {:.2} a sample", args[1], told.len(), pairs as f32 / samples.max(1) as f32);
    let mut at: Vec<_> = at.into_iter().collect();
    at.sort_by(|a, b| b.1 .0.cmp(&a.1 .0));
    for (p, (n, what)) in at.iter().take(12) {
        println!("   {n} pairs of trucks on one spot at the curb at {p:?}: {what}");
    }
    for (k, (n, m)) in seen {
        println!("   {n:5} {k}, {m:.1} m at most");
    }
}
