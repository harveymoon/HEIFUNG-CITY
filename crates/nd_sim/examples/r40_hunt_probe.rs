//! [r40-hunt] Runs a saved city and looks for what cannot be right: people,
//! vehicles, trains, ships, crews and building sites that stay put far too
//! long, and books that do not agree (a worker whose workplace does not list
//! them, more workers than jobs, more cars than bays). Not part of the game.
//!
//! `cargo run --profile fast -p nd_sim --features probes --example r40_hunt_probe -- <save.ron> [ticks] [show]`
use nd_minds::{HybridMind, MockBackend};
use nd_sim::citizens::Activity;
use nd_sim::World;
use std::collections::{BTreeMap, HashMap};

/// Since when a thing has been as it is now (its key), by id.
#[derive(Default)]
struct Still(HashMap<String, (String, u64, u64)>);

impl Still {
    fn note(&mut self, id: String, state: String, tick: u64) {
        let e = self.0.entry(id).or_insert_with(|| (state.clone(), tick, tick));
        if e.0 != state {
            *e = (state, tick, tick);
        }
        e.2 = tick;
    }
    /// Drops what was not seen this time.
    fn sweep(&mut self, tick: u64) {
        self.0.retain(|_, e| e.2 == tick);
    }
}

fn activity(a: &Activity) -> String {
    let s = format!("{a:?}");
    s.split([' ', '(', '{']).next().unwrap_or("").to_string()
}

fn books(w: &World) -> BTreeMap<String, Vec<String>> {
    let mut bad: BTreeMap<String, Vec<String>> = BTreeMap::new();
    let mut say = |k: &str, t: String| bad.entry(k.to_string()).or_default().push(t);
    let mut inside: HashMap<_, u32> = HashMap::new();
    for (id, c) in w.citizens.iter() {
        // A park's visitors are out on its ground, not inside.
        match &c.activity {
            Activity::Visiting(b) => *inside.entry(*b).or_default() += 1,
            Activity::Sitting { park, .. } => *inside.entry(*park).or_default() += 1,
            _ => {}
        }
        if let Some(b) = c.inside {
            if !w.buildings.contains_key(b) {
                say("inside a building that is gone", format!("{id:?} {}", c.name));
            }
        }
        match c.work.map(|b| w.buildings.get(b)) {
            Some(None) => say("works in a building that is gone", format!("{id:?} {}", c.name)),
            Some(Some(b)) if !b.workers.contains(&id) => say("workplace does not list the worker", format!("{id:?} {} at {}", c.name, b.name)),
            _ => {}
        }
        match c.home.map(|b| w.buildings.get(b)) {
            Some(None) => say("home is gone", format!("{id:?} {}", c.name)),
            Some(Some(b)) if !b.residents.contains(&id) => say("home does not list the resident", format!("{id:?} {} at {}", c.name, b.name)),
            _ => {}
        }
        match c.household.map(|h| w.households.get(h)) {
            Some(None) => say("household is gone", format!("{id:?}")),
            Some(Some(h)) if !h.members.contains(&id) => say("household does not list the member", format!("{id:?}")),
            Some(Some(h)) if h.home != c.home => say("household lives elsewhere", format!("{id:?} {:?} {:?}", h.home, c.home)),
            _ => {}
        }
        if c.hungry_days >= 5 {
            say("hungry 5 days or more", format!("{id:?} {} {} days", c.name, c.hungry_days));
        }
        if c.age > 115 || !(0.0..=1.001).contains(&c.satiety) || !(0.0..=1.001).contains(&c.mood) {
            say("age, mood or satiety out of range", format!("{id:?} age {} mood {} satiety {}", c.age, c.mood, c.satiety));
        }
    }
    for (id, b) in w.buildings.iter() {
        let at = w.lots.get(b.lot).map(|l| l.center);
        let who = format!("{id:?} {} {:?} at {:?}", b.name, b.land_use, at.map(|p| (p.x.round(), p.y.round())));
        if b.workers.len() > b.jobs as usize {
            say("more workers than jobs", format!("{who}: {} of {}, {:?}, units {} its own {}, back jobs {}, tenant {}", b.workers.len(), b.jobs, b.business().map(|z| (z.kind, z.closed, z.crews)), b.units.len(), b.units.iter().filter(|u| format!("{:?}", u.occupant) == "Main").count(), b.back_jobs, b.unit_of.is_some()));
        }
        if b.households.len() > b.homes as usize {
            say("more households than homes", format!("{who}: {} of {}", b.households.len(), b.homes));
        }
        if b.workers.iter().any(|c| w.citizens.get(*c).is_none_or(|c| c.work != Some(id))) {
            say("lists a worker who works elsewhere or is gone", who.clone());
        }
        if b.residents.iter().any(|c| w.citizens.get(*c).is_none_or(|c| c.home != Some(id))) {
            say("lists a resident who lives elsewhere or is gone", who.clone());
        }
        if b.parking_used > b.parking_capacity {
            say("more cars than bays", format!("{who}: {} of {}", b.parking_used, b.parking_capacity));
        }
        if b.condition < 0.0 || b.condition > 1.001 || b.rent < 0.0 || !b.rent.is_finite() {
            say("condition or rent out of range", format!("{who}: {} {}", b.condition, b.rent));
        }
        if let Some(z) = b.business() {
            if z.money < -50_000.0 {
                say("business over 50,000 in debt", format!("{who}: {:?} {:.0} broke {} closed {}", z.kind, z.money, z.broke_days, z.closed));
            }
            for (r, n) in &z.stock {
                if *n < -0.01 || !n.is_finite() {
                    say("negative stock", format!("{who}: {r:?} {n}"));
                }
            }
            for (r, n) in &z.inbound {
                if *n < -0.01 {
                    say("negative inbound", format!("{who}: {r:?} {n}"));
                }
            }
        }
        // A tenant stands on its host's lot; one coming down has given its up.
        if b.demolition.is_none() && w.lots.get(b.lot).is_none_or(|l| l.building != Some(b.unit_of.unwrap_or(id))) {
            say("its lot does not hold it", who.clone());
        }
        let n = inside.get(&id).copied().unwrap_or(0);
        if b.visitors as u32 > n + 3 {
            say("more visitors counted than people visiting", format!("{who}: {} counted, {n} visiting", b.visitors));
        }
    }
    for (id, h) in w.households.iter() {
        if h.members.is_empty() {
            say("household with no members", format!("{id:?}"));
        }
        if h.money < -20_000.0 {
            say("household over 20,000 in debt", format!("{id:?} {:.0}", h.money));
        }
    }
    // People out of doors far past the town's buildings (off the map).
    let (mut lo, mut hi) = (nd_sim::Vec2::splat(f32::MAX), nd_sim::Vec2::splat(f32::MIN));
    for l in w.lots.values() {
        lo = lo.min(l.center);
        hi = hi.max(l.center);
    }
    for (id, c) in w.citizens.iter() {
        let p = c.pos;
        if c.inside.is_none() && (p.x < lo.x - 600.0 || p.y < lo.y - 600.0 || p.x > hi.x + 600.0 || p.y > hi.y + 600.0) {
            say("outdoors 600 m or more past the last lot", format!("{id:?} {} at ({:.0},{:.0}) {}", c.name, p.x, p.y, activity(&c.activity)));
        }
    }
    for (id, l) in w.lots.iter() {
        if l.building.is_some_and(|b| !w.buildings.contains_key(b)) {
            say("lot holds a building that is gone", format!("{id:?}"));
        }
    }
    bad
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let mut w = World::read_save(&args[1]).expect("load");
    let ticks: u64 = args.get(2).and_then(|s| s.parse().ok()).unwrap_or(1440);
    let show: usize = args.get(3).and_then(|s| s.parse().ok()).unwrap_or(6);
    let mut minds = HybridMind::new(Box::new(MockBackend::default()));
    let mut still = Still::default();
    let end = w.clock.tick + ticks;
    println!("start day {} {}", w.clock.day() + 1, w.clock.format_hhmm());
    for (k, v) in books(&w) {
        println!("  AT LOAD {k}: {} e.g. {:?}", v.len(), &v[..v.len().min(show)]);
    }
    while w.clock.tick < end {
        w.tick(&mut minds);
        w.drain_events();
        let t = w.clock.tick;
        if !t.is_multiple_of(10) {
            continue;
        }
        let spot = |p: nd_sim::Vec2| format!("({:.0},{:.0})", p.x, p.y);
        for (id, c) in w.citizens.iter() {
            if c.inside.is_none() && !matches!(c.activity, Activity::Arriving) {
                still.note(format!("person {} {id:?}", activity(&c.activity)), spot(c.pos), t);
            }
            if c.activity.is_traveling() || matches!(c.activity, Activity::Waiting { .. }) {
                // Purpose and end too: a new trip is not the old one.
                let d = format!("{:?}", c.activity);
                let what = d.split("path:").next().unwrap_or("").trim_end_matches([' ', ',']).to_string();
                still.note(format!("trip {} {id:?}", activity(&c.activity)), what, t);
            }
        }
        for (id, c) in w.traffic.cars.iter() {
            still.note(format!("car {:?} {id:?}", w.vehicle_role(id)), spot(c.pos), t);
        }
        for (id, x) in w.rail.trains.iter() {
            still.note(format!("train {:?} {id:?}", x.kind), format!("s {:.0} of {} stops {}", x.s, x.poly.len(), x.next_stop), t);
        }
        for (id, x) in w.subway.trains.iter() {
            still.note(format!("metro {id:?}"), format!("s {:.0}", x.run.s), t);
        }
        for (id, x) in w.ports.ships.iter() {
            still.note(format!("ship {:?} {id:?}", x.kind), format!("s {:.0} docked {} {}", x.s, x.docked, x.path.first().map_or(String::new(), |p| spot(*p))), t);
        }
        for (id, x) in w.boats.boats.iter() {
            if let Some(tr) = &x.trip {
                still.note(format!("boat {:?} {id:?}", x.kind), format!("{:?} s {:.0} {}", tr.leg, tr.s, tr.to), t);
            }
        }
        for (id, x) in w.services.units.iter() {
            if x.state != nd_sim::services::UnitState::Idle {
                // Where its car is: a unit's own spot is where it last stood.
                let at = x.car.and_then(|c| w.traffic.cars.get(c)).map_or(x.pos, |c| c.pos);
                still.note(format!("unit {:?} {id:?}", x.kind), format!("{:?} inc {:?} {}", x.state, x.incident, spot(at)), t);
            }
        }
        for x in w.services.incidents.iter() {
            if x.resolved.is_none() {
                still.note(format!("incident {:?} {}", x.kind, x.id), format!("{:?} {}", x.stage, spot(x.pos)), t);
            }
        }
        for x in &w.cleanups {
            still.note(format!("cleanup {}", x.id), format!("{} of {} h {}", x.done, x.hours, spot(x.center)), t);
        }
        for (id, b) in w.buildings.iter() {
            if let Some(s) = &b.construction {
                still.note(format!("site {id:?} {} at {}", b.name, w.lots.get(b.lot).map_or(String::new(), |l| spot(l.center))), format!("{:.3} deliveries {} ordered {} {:?}", s.progress, s.deliveries, s.ordered, s.blocked), t);
            }
        }
        for (_, a) in w.airports.airports.iter() {
            for p in &a.planes {
                still.note(format!("plane {} {:?}", p.flight, p.kind), format!("{:?}", p.phase), t);
            }
        }
        still.sweep(t);
        if t.is_multiple_of(720) || t >= end {
            println!("== day {} {} pop {} treasury {:.0}", w.clock.day() + 1, w.clock.format_hhmm(), w.citizens.len(), w.economy.treasury);
            let mut by: BTreeMap<String, Vec<(u64, String)>> = BTreeMap::new();
            for (id, (s, since, _)) in &still.0 {
                let (kind, hours) = (id.split(' ').take(if id.starts_with("person") || id.starts_with("car") || id.starts_with("unit") || id.starts_with("trip") { 2 } else { 1 }).collect::<Vec<_>>().join(" "), (t - since) / 60);
                let limit = match kind.as_str() {
                    k if k.starts_with("trip") => 4,
                    "site" => 24,
                    "cleanup" => 30,
                    "incident" | "ship" | "boat" => 6,
                    _ => 3,
                };
                if hours >= limit {
                    by.entry(kind).or_default().push((hours, format!("{id}: {s}")));
                }
            }
            for (k, mut v) in by {
                v.sort_by(|a, b| b.cmp(a));
                println!("  still {k}: {}", v.len());
                for (h, s) in v.iter().take(show) {
                    println!("      {h} h {s}");
                }
            }
            for (k, v) in books(&w) {
                println!("  {k}: {} e.g. {:?}", v.len(), &v[..v.len().min(show)]);
            }
        }
    }
    if let Some(out) = args.get(4) {
        std::fs::write(out, w.to_ron().unwrap()).unwrap();
    }
}
