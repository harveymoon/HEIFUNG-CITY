//! [r19-crash] GR1b: where a city's crash victims come from (grown from
//! r19-fix7's probe). A day (or `hours`) on a save: crashes by cause, how
//! many were bad (written off), drivers hurt, by severity, by the road they
//! happened on (junction / street / highway, the lane's limit), the drivers'
//! profiles, the worst spots; pedestrians hit; medical calls, mutual aid,
//! people and treasury.
//!
//! cargo run --profile fast -p nd_sim --example r19_crash_probe -- save.ron [hours]

use std::collections::{BTreeMap, HashMap, HashSet};

use nd_sim::World;

#[derive(Default)]
struct Tally {
    n: u32,
    bad: u32,
    hurt: u32,
    sev: f32,
}

impl Tally {
    fn add(&mut self, bad: bool, hurt: usize, sev: f32) {
        self.n += 1;
        self.bad += bad as u32;
        self.hurt += hurt as u32;
        self.sev += sev;
    }
}

fn show(title: &str, m: &BTreeMap<String, Tally>) {
    println!(" by {title}:");
    for (k, t) in m {
        println!("   {k:<34} {:>4} crashes {:>4} bad {:>4} hurt  mean sev {:.2}", t.n, t.bad, t.hurt, t.sev / t.n.max(1) as f32);
    }
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let src = args.get(1).cloned().expect("save path");
    let hours: u64 = args.get(2).and_then(|s| s.parse().ok()).unwrap_or(24);
    let mut w = World::read_save(&src).expect("load");
    let mut minds = nd_minds::RuleBasedMind::default();
    let (pop0, cash0) = (w.citizens.len(), w.economy.treasury);
    println!("{src}: day {} {:02}:00, people {pop0}, treasury {cash0:.0}, cars on the road {}", w.clock.day() + 1, w.clock.hour(), w.traffic.cars.len());
    let mut last = w.driving.recent.iter().map(|r| r.id).max().unwrap_or(0);
    let (mut by_cause, mut by_sev, mut by_road, mut by_who) = (BTreeMap::new(), BTreeMap::new(), BTreeMap::new(), BTreeMap::new());
    let mut spots: HashMap<(i32, i32), (u32, u32, String)> = HashMap::new();
    let (mut peds, mut mutual, mut oot_fees, mut red_runs) = (0u32, 0u32, 0f32, 0u32);
    let (mut med_all, mut med_road) = (0u32, 0u32);
    // Calls already in the save's log are not today's.
    let mut seen: HashSet<u32> = w.services.incidents.iter().map(|i| i.id).collect();
    let mut odd = 0;
    let mut ped_spots: HashMap<(i32, i32), (u32, u32, f32)> = HashMap::new();
    let mut ped_speed: BTreeMap<String, u32> = BTreeMap::new();
    let mut ped_kind: BTreeMap<String, u32> = BTreeMap::new();
    let mut ped_seen: HashSet<(u64, nd_sim::CitizenId)> = HashSet::new();
    let mut patients: HashMap<nd_sim::CitizenId, u32> = HashMap::new();
    let mut stories: BTreeMap<String, u32> = BTreeMap::new();
    let end = w.clock.tick + hours * 60;
    let mut car_samples = (0u64, 0u64);
    let mut waits = (0u64, 0u64);
    let mut why: BTreeMap<String, u32> = BTreeMap::new();
    let flush = |w: &World, peds: &mut u32, mutual: &mut u32, fees: &mut f32, red: &mut u32| {
        *peds += w.peds.collisions_today;
        *mutual += w.services.stats.mutual_aid_today;
        *fees += w.services.stats.out_of_town_fees_today;
        *red += w.driving.red_runs_today;
    };
    while w.clock.tick < end {
        if w.clock.minute_of_day() == 1439 {
            flush(&w, &mut peds, &mut mutual, &mut oot_fees, &mut red_runs);
        }
        let t_before = w.clock.tick;
        w.tick(&mut minds);
        for r in w.peds.recent.iter().filter(|r| r.tick >= t_before && r.hurt && ped_seen.insert((r.tick, r.citizen))) {
            let cr = w.walk.crossings.iter().enumerate().filter(|(_, c)| c.mid.distance(r.pos) < 20.0).min_by(|a, b| a.1.mid.distance(r.pos).total_cmp(&b.1.mid.distance(r.pos))).map(|(i, _)| i);
            let what = cr
                .map(|i| {
                    let c = &w.walk.crossings[i];
                    let info = w.peds.crossings.get(i);
                    let sig = info.is_some_and(|x| x.signal.is_some());
                    let lanes = info.map(|x| x.lanes.iter().map(|&(l, _)| { let ln = &w.traffic.net.lanes[l as usize]; (ln.is_connector(), (ln.speed_limit * 3.6).round() as i32) }).collect::<Vec<_>>()).unwrap_or_default();
                    let conn = lanes.iter().filter(|x| x.0).count();
                    let lim = lanes.iter().map(|x| x.1).max().unwrap_or(0);
                    format!("{:?}{}{} lanes {} (junction {conn}) max {lim} km/h", c.kind, if sig { " signal" } else { "" }, if c.button { " button" } else { "" }, lanes.len())
                })
                .unwrap_or_else(|| "no crossing within 20 m".into());
            *ped_kind.entry(what).or_insert(0u32) += 1;
            let key = ((r.pos.x / 60.0).floor() as i32, (r.pos.y / 60.0).floor() as i32);
            let e = ped_spots.entry(key).or_insert((0, 0, 0.0));
            e.0 += 1;
            e.1 += r.jaywalking as u32;
            e.2 += r.speed;
            let b = format!("{:>2}-{:<2} m/s {}", (r.speed / 2.0).floor() * 2.0, (r.speed / 2.0).floor() * 2.0 + 2.0, if r.jaywalking { "jaywalking" } else { "lawful" });
            *ped_speed.entry(b).or_insert(0u32) += 1;
        }
        w.drain_events();
        let fresh: Vec<_> = w.driving.recent.iter().filter(|r| r.id > last).cloned().collect();
        for r in &fresh {
            let bad = r.severity >= 0.4;
            let hurt = r.injured.len();
            by_cause.entry(format!("{:?}", r.cause)).or_insert_with(Tally::default).add(bad, hurt, r.severity);
            let sb = format!("sev {:.1}-{:.1}", (r.severity * 10.0).floor() / 10.0, (r.severity * 10.0).floor() / 10.0 + 0.1);
            by_sev.entry(sb).or_insert_with(Tally::default).add(bad, hurt, r.severity);
            // The cars still carry the crash: their road and drivers.
            let cars: Vec<_> = w.traffic.cars.iter().filter(|(_, c)| c.drive.crash.is_some_and(|cs| cs.id == r.id)).map(|(id, _)| id).collect();
            let road = cars
                .first()
                .map(|&c| {
                    let car = &w.traffic.cars[c];
                    let lane = &w.traffic.net.lanes[car.route[car.idx.min(car.route.len().saturating_sub(1))] as usize];
                    let kind = if lane.is_connector() { "junction" } else if lane.highway { "highway" } else if lane.ramp { "ramp" } else { "street" };
                    format!("{:?} {kind} limit {:.0} km/h", r.cause, lane.speed_limit * 3.6)
                })
                .unwrap_or_else(|| format!("{:?} (cars gone)", r.cause));
            by_road.entry(road).or_insert_with(Tally::default).add(bad, hurt, r.severity);
            for &c in &cars {
                let car = &w.traffic.cars[c];
                let p = &car.drive.profile;
                let who = if car.siren {
                    "siren".to_string()
                } else if car.bus.is_some() || car.cargo.is_some() {
                    "bus/lorry".to_string()
                } else if p.ignores_signals {
                    "pack leader".to_string()
                } else if p.drunk >= 0.5 {
                    "drunk".to_string()
                } else if car.model.body.two_wheeler() {
                    format!("bike/moto compliance {:.1}", (p.compliance * 5.0).round() / 5.0)
                } else {
                    format!("car compliance {:.1}", (p.compliance * 5.0).round() / 5.0)
                };
                by_who.entry(format!("{:?} {who}", r.cause)).or_insert_with(Tally::default).add(bad, 0, r.severity);
            }
            let key = ((r.pos.x / 60.0).floor() as i32, (r.pos.y / 60.0).floor() as i32);
            let e = spots.entry(key).or_insert((0, 0, r.place.clone()));
            e.0 += 1;
            e.1 += hurt as u32;
        }
        last = w.driving.recent.iter().map(|r| r.id).max().unwrap_or(last).max(last);
        for i in w.services.incidents.iter() {
            if i.kind == nd_sim::IncidentKind::Medical && seen.insert(i.id) {
                med_all += 1;
                med_road += i.on_road as u32;
                let who = i.citizen.and_then(|c| w.citizens.get(c));
                if let Some(c) = i.citizen {
                    *patients.entry(c).or_insert(0u32) += 1;
                }
                // What the patient last remembered: the story of the call.
                let story: String = who.and_then(|c| c.memories.last()).map(|m| m.text.chars().take(28).collect()).unwrap_or_else(|| "(nobody)".into());
                if i.on_road && odd < 15 && !story.starts_with("Hit by a car") {
                    odd += 1;
                    let roles: Vec<String> = i.people.iter().map(|p| p.role.clone()).collect();
                    let crash_near = w.services.incidents.iter().filter(|x| x.kind == nd_sim::IncidentKind::Crash && x.pos.distance(i.pos) < 40.0).map(|x| (x.id, x.started, x.people.len())).collect::<Vec<_>>();
                    let ped = i.citizen.is_some_and(|c| w.peds.recent.iter().any(|r| r.citizen == c));
                    println!("   odd road medical {} t{} started {} {:?} roles {:?} thought {:?} activity {:?} ped_recent {ped} crash scenes near {:?}", i.id, w.clock.tick, i.started, i.pos, roles, who.map(|c| c.thought.clone()), who.map(|c| format!("{:?}", c.activity)), crash_near);
                }
                let e = stories.entry(format!("{} {story}", if i.on_road { "road" } else { "off " })).or_insert(0u32);
                *e += 1;
            }
        }
        if w.clock.tick % 60 == 0 {
            car_samples.0 += w.traffic.cars.len() as u64;
            car_samples.1 += 1;
            waits.0 += w.peds.waiting_now as u64;
            let standing: Vec<_> = w.traffic.cars.iter().filter(|(_, c)| c.stalled >= 120.0).map(|(id, _)| id).collect();
            waits.1 += standing.len() as u64;
            for id in standing {
                *why.entry(w.traffic.stop_reason(id).key().to_string()).or_insert(0u32) += 1;
            }
        }
    }
    if w.clock.minute_of_day() != 0 {
        flush(&w, &mut peds, &mut mutual, &mut oot_fees, &mut red_runs);
    }
    show("cause", &by_cause);
    show("severity", &by_sev);
    show("road", &by_road);
    show("car (each car in a crash; hurt not split)", &by_who);
    let mut s: Vec<_> = spots.into_iter().collect();
    s.sort_by(|a, b| b.1 .0.cmp(&a.1 .0).then(a.0.cmp(&b.0)));
    println!(" worst 60 m spots:");
    for ((x, y), (n, h, place)) in s.iter().take(10) {
        println!("   ({:>6},{:>6}) {n:>3} crashes {h:>3} hurt  by {place}", x * 60 + 30, y * 60 + 30);
    }
    println!(" pedestrians hurt by car speed:");
    for (k, n) in &ped_speed {
        println!("   {k:<26} {n:>4}");
    }
    println!(" pedestrians hurt by crossing:");
    for (k, n) in &ped_kind {
        println!("   {k:<60} {n:>4}");
    }
    let mut ps: Vec<_> = ped_spots.into_iter().collect();
    ps.sort_by(|a, b| b.1 .0.cmp(&a.1 .0).then(a.0.cmp(&b.0)));
    println!(" worst 60 m spots for pedestrians hurt:");
    for ((x, y), (n, jay, sp)) in ps.iter().take(12) {
        println!("   ({:>6},{:>6}) {n:>3} hurt, {jay} jaywalking, mean car speed {:.1} m/s", x * 60 + 30, y * 60 + 30, sp / (*n).max(1) as f32);
    }
    println!(" medical calls by the patient's last memory:");
    let mut st: Vec<_> = stories.into_iter().collect();
    st.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
    for (k, n) in st.iter().take(25) {
        println!("   {n:>4}  {k}");
    }
    let repeat = patients.values().filter(|&&n| n > 1).count();
    println!(" distinct patients {}, of them with more than one call {repeat} (max {})", patients.len(), patients.values().max().unwrap_or(&0));
    let total: u32 = by_cause.values().map(|t| t.n).sum();
    let hurt: u32 = by_cause.values().map(|t| t.hurt).sum();
    let bad: u32 = by_cause.values().map(|t| t.bad).sum();
    println!(
        " all: {total} crashes, {bad} bad, {hurt} drivers hurt; red runs {red_runs}; pedestrians hit and hurt {peds}; medical calls {med_all} (on the road {med_road}); mutual aid {mutual}; out-of-town fees {oot_fees:.0}; cars on the road (hourly mean) {:.0}",
        car_samples.0 as f64 / car_samples.1.max(1) as f64
    );
    println!(" hourly means: walkers waiting at kerbs {:.0}, cars standing 2 min+ {:.0}; near misses at crossings today {}", waits.0 as f64 / car_samples.1.max(1) as f64, waits.1 as f64 / car_samples.1.max(1) as f64, w.peds.near_misses_today);
    println!(" cars standing 2 min+ by reason (hourly samples summed): {why:?}");
    println!(" people {pop0} -> {}, treasury {cash0:.0} -> {:.0} ({:+.0})", w.citizens.len(), w.economy.treasury, w.economy.treasury - cash0);
}
