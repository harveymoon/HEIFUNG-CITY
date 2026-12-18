//! [r40-people] One-day census of the round's people bugs, per save:
//! riders and walkers up in the air beside a viaduct at the start of a
//! trip, walkers out over open water, people jumping a level, train
//! riders, drone taxi flights and forced landings with a rider (and where
//! they were set down), and the city numbers and fingerprint. (Fix pass)
//! People standing out in open water every 6 h, new "No way through" and
//! "cut off by water" thoughts (where, and what they remembered last), air
//! taxi give-ups, and riders let off a train at the east end of DC2's line.
//!
//! ```text
//! cargo run --profile fast -p nd_sim --features probes --example r40_people_probe -- [--hours N] <save.ron>...
//! ```

use glam::Vec2;
use nd_minds::{HybridMind, MockBackend};
use nd_sim::air::{Job, Phase};
use nd_sim::citizens::{Citizen, CitizenId, TravelMode};
use nd_sim::landscape::WATER_LEVEL;
use nd_sim::{Activity, MindProvider, World};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::time::Instant;

#[derive(Default)]
struct Tally {
    n: u64,
    who: HashSet<CitizenId>,
    at: BTreeMap<(i32, i32), u64>,
    sample: Vec<String>,
}

fn add(t: &mut BTreeMap<String, Tally>, k: String, id: CitizenId, p: Vec2, s: String) {
    let e = t.entry(k).or_default();
    e.n += 1;
    *e.at.entry(((p.x / 40.0).round() as i32 * 40, (p.y / 40.0).round() as i32 * 40)).or_default() += 1;
    if e.who.insert(id) && e.sample.len() < 5 {
        e.sample.push(s);
    }
}

fn kind(c: &Citizen) -> &'static str {
    match &c.activity {
        Activity::Traveling { .. } => {
            if c.mode == TravelMode::Bike {
                "bike"
            } else {
                "foot"
            }
        }
        _ => "still",
    }
}

fn wet(w: &World, p: Vec2) -> bool {
    w.landscape.is_water(p) && w.ground_height(p) < WATER_LEVEL && w.ground.decks_at(p).is_empty() && w.pier_deck_at(p).is_none() && !w.lots.values().any(|l| nd_sim::geom::point_in_polygon(p, &l.polygon))
}

/// The ways, lots and surfaces about a place.
fn about(w: &World, p: Vec2) {
    println!("== {p}: ground {:.2} decks {:?} water {:.1}", w.ground_height(p), w.ground.decks_at(p), w.landscape.water_distance(p));
    for (lid, l) in w.lots.iter().filter(|(_, l)| l.center.distance(p) < 40.0) {
        let s = w.roads.try_segment(l.front_segment);
        let n = w.roads.node(l.access_node);
        let door = l.building.and_then(|b| w.building_entrance(b));
        println!("   lot {lid:?} {:?} building {:?} door {door:?} front {:?} (viaduct {:?} bridge {:?}) access node {:?} at {} level {:.1}", l.land_use, l.building, l.front_segment, s.map(|s| s.viaduct), s.map(|s| s.bridge), l.access_node, n.pos, n.level);
    }
    for sid in w.roads.segments_near(p, 20.0) {
        let s = w.roads.segment(sid);
        let (a, b) = w.roads.segment_points(sid);
        let (t, q) = nd_sim::geom::project_on_segment(p, a, b);
        let (na, nb) = (w.roads.node(s.a), w.roads.node(s.b));
        println!("   {sid:?} {:?} {a}->{b} nodes {:?} {:?} levels {:.1} {:.1} tunnel {} bridge {} viaduct {} half {:.1} d {:.1} z {:.2} (ends {:.2} {:.2}, ground there {:.2})", s.kind, s.a, s.b, na.level, nb.level, s.tunnel, s.bridge, s.viaduct, s.half_width(), q.distance(p), w.road_height(sid, t), w.road_height(sid, 0.0), w.road_height(sid, 1.0), w.ground_height(q));
    }
}

fn main() {
    let mut hours: u64 = 24;
    let mut cities = Vec::new();
    let mut at: Vec<Vec2> = Vec::new();
    let mut args = std::env::args().skip(1);
    while let Some(a) = args.next() {
        match a.as_str() {
            "--hours" => hours = args.next().and_then(|v| v.parse().ok()).expect("--hours N"),
            "--at" => {
                let v: Vec<f32> = args.next().expect("--at x,y").split(',').map(|s| s.parse().unwrap()).collect();
                at.push(Vec2::new(v[0], v[1]));
            }
            _ => cities.push(a),
        }
    }
    for city in cities {
        let mut minds: Box<dyn MindProvider> = Box::new(HybridMind::new(Box::new(MockBackend::default())));
        let mut w = World::read_save(&city).unwrap_or_else(|e| panic!("{city}: {e}"));
        if !at.is_empty() {
            for &p in &at {
                about(&w, p);
            }
            continue;
        }
        let trips = |w: &World| -> HashMap<CitizenId, Vec<Vec2>> { w.citizens.iter().filter_map(|(id, c)| if let Activity::Traveling { path, .. } = &c.activity { Some((id, path.clone())) } else { None }).collect() };
        let loaded = trips(&w);
        let mut t: BTreeMap<String, Tally> = BTreeMap::new();
        let mut last: HashMap<CitizenId, (Vec2, f32, &'static str)> = HashMap::new();
        let mut still: HashMap<CitizenId, Vec2> = HashMap::new();
        let mut train_riders = HashSet::new();
        let mut boardings = 0u64;
        let mut on_train_before: HashSet<CitizenId> = w.citizens.iter().filter(|(_, c)| matches!(c.activity, Activity::OnTrain { .. })).map(|(id, _)| id).collect();
        // Drones: flights flown, forced landings (with a rider), ticks held with a rider.
        let mut flights = 0u64;
        let (mut forced, mut forced_rider, mut forced_wet) = (0u64, 0u64, 0u64);
        let mut held_rider = 0u64;
        let mut forced_at = Vec::new();
        // Per drone with a rider aboard: (battery when the rider got in, tick, ticks held, pad-to-pad metres).
        let mut trip: HashMap<nd_sim::air::DroneId, (f32, u64, u32, f32)> = HashMap::new();
        let mut drone_was: HashMap<nd_sim::air::DroneId, (bool, Job, u32)> = w.air.drones.iter().map(|(id, d)| (id, (d.grounded, d.job, d.flights_total))).collect();
        let mut times = Vec::new();
        // Trains: when each was first seen, its kind and way; how long each ran; the longest a freight train waited out of town.
        let mut seen_trains: HashMap<nd_sim::rail::TrainId, (u64, bool, bool)> = HashMap::new();
        let mut ran: Vec<(bool, bool, u64)> = Vec::new();
        let mut freight_wait_max = 0u64;
        let (mut p0, mut f0) = (w.rail.stats.passenger_trains_today, w.rail.stats.freight_trains_today);
        let (mut ptrains, mut ftrains) = (0u32, 0u32);
        let mut set_down: Vec<(CitizenId, u64)> = Vec::new();
        // What each person was doing before they set off on the trip they are on.
        let mut before: HashMap<CitizenId, (String, Vec2)> = HashMap::new();
        let mut doing: HashMap<CitizenId, (&'static str, Vec2, Option<Vec2>)> = HashMap::new();
        let mut before_leg: HashMap<CitizenId, Option<nd_sim::BuildingId>> = HashMap::new();
        // Each rider's train when last seen aboard: (train, in its passenger list, its stops left, its way).
        let mut riding: HashMap<CitizenId, (nd_sim::rail::TrainId, bool, Vec<nd_sim::BuildingId>, bool, Option<nd_sim::BuildingId>)> = HashMap::new();
        // (review) People standing out in open water every 6 h, new "No way
        // through" and "cut off by water" thoughts, air taxi give-ups.
        let mut adrift = Vec::new();
        let (mut no_way, mut cut_off) = (0u64, 0u64);
        let mut thought_was: HashMap<CitizenId, String> = w.citizens.iter().map(|(id, c)| (id, c.thought.clone())).collect();
        let (mut gave_up, mut gave_up0) = (0u32, w.air.stats.gave_up_today);
        for k in 0..hours * 60 {
            if k % 360 == 0 {
                let out: Vec<_> = w.citizens.iter().filter(|(_, c)| c.inside.is_none() && matches!(c.activity, Activity::Idle | Activity::Waiting { .. } | Activity::Traveling { .. }) && wet(&w, c.pos)).collect();
                adrift.push(out.len());
                for (id, c) in out {
                    add(&mut t, format!("STANDING IN OPEN WATER at {:02}h", k / 60), id, c.pos, format!("({:.0},{:.0}) {} | {}", c.pos.x, c.pos.y, c.activity.label(), c.thought));
                }
            }
            // Riders aboard each train, to see who is carried off the end of the line.
            let aboard: Vec<(nd_sim::rail::TrainId, Vec<CitizenId>, Vec<nd_sim::BuildingId>, bool)> = w.rail.trains.iter().map(|(id, t)| (id, t.passengers.clone(), t.stops.iter().map(|s| s.0).collect(), t.westbound)).collect();
            let t0 = Instant::now();
            w.tick(&mut *minds);
            for (tid, ps, stops, west) in &aboard {
                if w.rail.trains.contains_key(*tid) || ps.is_empty() {
                    continue;
                }
                for p in ps {
                    let Some(c) = w.citizens.get(*p) else { continue };
                    let alight = before_leg.get(p).copied().flatten();
                    let off_at = alight.and_then(|a| stops.iter().position(|s| *s == a));
                    add(&mut t, format!("CARRIED OFF THE END OF THE LINE ({})", if *west { "westbound" } else { "eastbound" }), *p, c.pos, format!("{} ({:.0},{:.0}) alight {alight:?} at stop {off_at:?} of {} | {}", w.clock.format_hhmm(), c.pos.x, c.pos.y, stops.len(), c.thought));
                }
            }
            times.push(t0.elapsed().as_secs_f64() * 1e3);
            w.drain_events();
            let tick = w.clock.tick;
            for (tid, t) in w.rail.trains.iter() {
                seen_trains.entry(tid).or_insert((tick, t.kind == nd_sim::rail::TrainKind::Freight, t.westbound));
            }
            seen_trains.retain(|tid, (t0, fr, west)| {
                let alive = w.rail.trains.contains_key(*tid);
                if !alive {
                    ran.push((*fr, *west, tick - *t0));
                }
                alive
            });
            if let Some(f) = w.rail.freight_waiting {
                freight_wait_max = freight_wait_max.max(tick - f);
            }
            let (p1, f1) = (w.rail.stats.passenger_trains_today, w.rail.stats.freight_trains_today);
            ptrains += p1.saturating_sub(p0);
            ftrains += f1.saturating_sub(f0);
            (p0, f0) = (p1, f1);
            for (id, d) in w.air.drones.iter() {
                let (g, job, ft) = drone_was.get(&id).copied().unwrap_or((d.grounded, d.job, d.flights_total));
                flights += d.flights_total.saturating_sub(ft) as u64;
                if let Job::Taxi { aboard: true, from, to, .. } = d.job {
                    let m = w.air.pad(from).zip(w.air.pad(to)).map_or(0.0, |(a, b)| a.pos.distance(b.pos));
                    trip.entry(id).or_insert((d.battery, w.clock.tick, 0, m));
                } else if !d.grounded {
                    trip.remove(&id);
                }
                if d.grounded && !g {
                    forced += 1;
                    if let Job::Taxi { aboard: true, rider, to, .. } = job {
                        if forced_at.len() < 12 {
                            let slots = w.air.pad(to).map_or(0, |p| p.slots);
                            let on: Vec<String> = w.air.drones.values().filter(|o| o.at == Some(to) || o.booked.is_some_and(|b| b.0 == to) || (o.phase == Phase::Holding && o.dest == Some(to))).map(|o| format!("{} {} b{:.2} at {} booked {}", o.phase.label(), o.job.label(), o.battery, o.at == Some(to), o.booked.is_some())).collect();
                            forced_at.push(format!("   pad {to:?} {slots} slots: {on:?}"));
                        }
                        forced_rider += 1;
                        set_down.push((rider, w.clock.tick));
                        if forced_at.len() < 12 {
                            let (b0, t0, held, m) = trip.get(&id).copied().unwrap_or_default();
                            forced_at.push(format!("{} ({:.0},{:.0}) battery {:.2}, at boarding {b0:.2} {} ticks ago, held {held} ticks, pad to pad {m:.0} m, from base {:.0} m", w.clock.format_hhmm(), d.pos.x, d.pos.y, d.battery, w.clock.tick - t0, w.air.pad(d.base).map_or(0.0, |p| p.pos.distance(d.pos))));
                        }
                    }
                }
                if d.phase == Phase::Holding && matches!(d.job, Job::Taxi { aboard: true, .. }) {
                    held_rider += 1;
                    if let Some(x) = trip.get_mut(&id) {
                        x.2 += 1;
                    }
                }
                drone_was.insert(id, (d.grounded, d.job, d.flights_total));
            }
            // A rider set down: where they stand the tick after.
            for (rid, tick) in std::mem::take(&mut set_down) {
                if w.clock.tick > tick {
                    if let Some(c) = w.citizens.get(rid) {
                        if wet(&w, c.pos) {
                            forced_wet += 1;
                        }
                    }
                } else {
                    set_down.push((rid, tick));
                }
            }
            gave_up += w.air.stats.gave_up_today.saturating_sub(gave_up0);
            gave_up0 = w.air.stats.gave_up_today;
            let mut now_still = HashMap::new();
            let mut on_train = HashSet::new();
            for (id, c) in w.citizens.iter() {
                if thought_was.get(&id) != Some(&c.thought) {
                    if c.thought.starts_with("No way through") {
                        no_way += 1;
                        add(&mut t, "NO WAY THROUGH (new)".to_string(), id, c.pos, format!("{} ({:.0},{:.0}) open water {} home {:?} doing {:?}", w.clock.format_hhmm(), c.pos.x, c.pos.y, wet(&w, c.pos), c.home.and_then(|h| w.building_entrance(h)).map(|e| (e.x as i32, e.y as i32)), doing.get(&id).map(|d| d.0)) + &format!(" | {:?}", c.memories.iter().rev().take(3).map(|m| m.text.to_string()).collect::<Vec<_>>()));
                    } else if c.thought == "No way across the water from here." {
                        cut_off += 1;
                        add(&mut t, "CUT OFF BY WATER".to_string(), id, c.pos, format!("{} ({:.0},{:.0}) {:?}", w.clock.format_hhmm(), c.pos.x, c.pos.y, c.activity.label()));
                    }
                    thought_was.insert(id, c.thought.clone());
                }
                let first = if let Activity::Traveling { path, .. } = &c.activity { path.first().copied() } else { None };
                let now = (c.activity.label(), c.pos, first);
                if let Some(was) = doing.get(&id) {
                    if was.2 != now.2 {
                        before.insert(id, (format!("{} to_car {}", was.0, c.to_car.is_some()), was.1));
                    }
                }
                doing.insert(id, now);
                if let Activity::OnTrain { train } = c.activity {
                    let alight = match c.transit.map(|t| t.leg) { Some(nd_sim::transit::TransitLeg::Rail { alight, .. }) => Some(alight), _ => None };
                    let x = w.rail.trains.get(train).map(|t| (t.passengers.contains(&id), t.stops[t.next_stop.min(t.stops.len())..].iter().map(|s| s.0).collect::<Vec<_>>(), t.westbound)).unwrap_or((false, Vec::new(), false));
                    riding.insert(id, (train, x.0, x.1, x.2, alight));
                } else if let Some((train, listed, left, west, alight)) = riding.remove(&id) {
                    if c.pos.distance(Vec2::new(4600.0, -2900.0)) < 700.0 {
                        add(&mut t, "OFF A TRAIN AT THE EAST END".to_string(), id, c.pos, format!("{} ({:.0},{:.0}) train alive {} listed {listed} westbound {west} alight {alight:?} in stops left {:?} ({} left) now {} | {}", w.clock.format_hhmm(), c.pos.x, c.pos.y, w.rail.trains.contains_key(train), alight.map(|a| left.contains(&a)), left.len(), c.activity.label(), alight.and_then(|a| w.buildings.get(a)).map_or(String::new(), |b| b.name.clone())));
                    }
                }
                if matches!(c.activity, Activity::OnTrain { .. }) {
                    before_leg.insert(id, match c.transit.map(|t| t.leg) { Some(nd_sim::transit::TransitLeg::Rail { alight, .. }) => Some(alight), _ => None });
                    on_train.insert(id);
                    train_riders.insert(id);
                    if !on_train_before.contains(&id) {
                        boardings += 1;
                    }
                }
                if c.inside.is_some() || !c.is_visible() {
                    last.remove(&id);
                    continue;
                }
                let p = c.pos;
                let k = kind(c);
                let z = nd_sim::rider_pose::drawn_height(&w, c, p);
                if let Some(&(q, y, was)) = last.get(&id) {
                    let d = q.distance(p);
                    if d <= 6.0 && (z - y).abs() > 4.0 + d {
                        add(&mut t, format!("FLIP over 4 m + distance, {was}->{k}"), id, p, format!("{} ({:.0},{:.0}) moved {d:.1} from {y:.1} to {z:.1}, ground {:.1}", w.clock.format_hhmm(), p.x, p.y, w.ground_height(p)));
                    }
                }
                last.insert(id, (p, z, k));
                let Activity::Traveling { path, idx, purpose, .. } = &c.activity else {
                    now_still.insert(id, p);
                    continue;
                };
                if wet(&w, p) {
                    let was = if loaded.get(&id) == Some(path) { "trip from before the save" } else { "new trip" };
                    let off = -w.landscape.water_distance(p);
                    let far = if off > 15.0 { "over 15 m out" } else { "near the bank" };
                    add(&mut t, format!("WATER {k} {was} {far}"), id, p, format!("{} ({:.0},{:.0}) {off:.0} m out, {purpose:?} leg {idx}/{} to {:?} path {:?} mode {:?} before {:?}", w.clock.format_hhmm(), p.x, p.y, path.len(), path.get(*idx), path.iter().take(4).map(|q| (q.x as i32, q.y as i32)).collect::<Vec<_>>(), c.mode, before.get(&id)));
                }
                let g = w.ground_height(p);
                let Some(zw) = w.walker_way_height(c, p) else { continue };
                if zw - g < 4.0 || w.walker_level(c, p) > 0.0 || w.pier_deck_at(p).is_some() {
                    continue;
                }
                // The nearest way at that height: how far outside its edge.
                let mut out = f32::MAX;
                for sid in w.roads.segments_near(p, 60.0) {
                    let s = w.roads.segment(sid);
                    if s.is_rail() || s.tunnel {
                        continue;
                    }
                    let (a, b) = w.roads.segment_points(sid);
                    let (u, q) = nd_sim::geom::project_on_segment(p, a, b);
                    if (w.road_height(sid, u) - zw).abs() < 1.5 {
                        out = out.min(q.distance(p) - s.half_width() - if s.is_street() { nd_sim::zoning::SIDEWALK } else { 0.0 });
                    }
                }
                let deck = w.ground.decks_at(p).iter().any(|d| (d - zw).abs() < 1.5);
                let air = !deck && out > 1.5;
                let pts: Vec<String> = path.iter().skip(idx.saturating_sub(1)).take(3).map(|q| format!("({:.0},{:.0})", q.x, q.y)).collect();
                let note = format!("{} ({:.0},{:.0}) leg {idx}/{} z {zw:.1} ground {g:.1} off the way's edge {out:.1} path {}", w.clock.format_hhmm(), p.x, p.y, path.len(), pts.join(" "));
                if air {
                    add(&mut t, format!("FLOATING {k} 4 m up, beside any deck"), id, p, note.clone());
                }
                if still.get(&id).is_some_and(|q| q.distance(p) < 0.5) {
                    add(&mut t, format!("SET OFF {k} from the ground, put 4 m up without moving{}", if air { ", in the air" } else { ", on a deck" }), id, p, note);
                }
            }
            still = now_still;
            on_train_before = on_train;
        }
        times.sort_by(f64::total_cmp);
        let n = times.len().max(1);
        let (h, _) = w.fingerprint().expect("fingerprint");
        println!("== {city} ({hours} h)");
        println!(
            "  pop {} treasury {:.0} fingerprint {h:016x} | tick mean {:.1} p95 {:.1} max {:.1}",
            w.citizens.len(),
            w.economy.treasury,
            times.iter().sum::<f64>() / n as f64,
            times[(n - 1) * 95 / 100],
            times[n - 1]
        );
        println!("  TRAIN riders {} people, {boardings} boardings; trains run: passenger {ptrains}, freight {ftrains}; longest a freight train waited {freight_wait_max} ticks; fares {:.0}", train_riders.len(), w.rail.stats.fares_today);
        for (fr, west) in [(false, false), (false, true), (true, false)] {
            let v: Vec<u64> = ran.iter().filter(|r| r.0 == fr && r.1 == west).map(|r| r.2).collect();
            if !v.is_empty() {
                println!("    {} {}: {} finished, ticks on the line mean {:.0} max {}", if fr { "freight" } else { "passenger" }, if west { "westbound" } else { "eastbound" }, v.len(), v.iter().sum::<u64>() as f64 / v.len() as f64, v.iter().max().unwrap());
            }
        }
        for (tid, (t0, fr, west)) in &seen_trains {
            let t = &w.rail.trains[*tid];
            println!("    still on the line: {} {} since {} ticks, s {:.0}/{:.0} held {} state {:?}", if *fr { "freight" } else { "passenger" }, if *west { "westbound" } else { "eastbound" }, w.clock.tick - t0, t.s, t.total(), t.held, w.rail.state(*tid));
        }
        println!("  STANDING IN OPEN WATER every 6 h {adrift:?}; new \"No way through\" {no_way}; cut off by water {cut_off}");
        println!("  DRONES gave up waiting {gave_up}; flights {flights}, forced landings {forced} (with a rider {forced_rider}, set down on water {forced_wet}), ticks holding with a rider {held_rider} ");
        for f in &forced_at {
            println!("      {f}");
        }
        for (k, x) in &t {
            let mut v: Vec<_> = x.at.iter().collect();
            v.sort_by(|a, b| b.1.cmp(a.1));
            println!("  {k}: {} ticks, {} people, worst {:?}", x.n, x.who.len(), &v[..v.len().min(4)]);
            for s in &x.sample {
                println!("      {s}");
            }
        }
    }
}
