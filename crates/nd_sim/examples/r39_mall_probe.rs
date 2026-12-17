//! Who is inside the malls each hour, how they came, and what stands in
//! the malls' lots.
//!
//! cargo run --profile fast -p nd_sim --example mall_lot_probe -- save.ron [hours]

use nd_sim::vehicle::CarPlace;
use nd_sim::{BuildingId, CitizenId, World};
use std::collections::{HashMap, HashSet};

/// Whose cars stand in the malls' lots now.
fn whose(w: &World, malls: &[BuildingId]) {
    let mut by: std::collections::BTreeMap<String, (u32, f32)> = Default::default();
    let mut shown = 0;
    for (vid, v) in w.vehicles.cars.iter() {
        let Some(s) = v.spot().filter(|s| s.kind.uses_building()) else { continue };
        let Some(m) = s.building.filter(|b| malls.contains(b)) else { continue };
        let o = w.citizens.get(v.owner);
        let at = w.building_entrance(m).unwrap_or(s.pos);
        let far = |b: Option<BuildingId>| b.and_then(|b| w.building_entrance(b)).map(|e| e.distance(at));
        let part = |b: Option<BuildingId>| b.is_some_and(|b| w.host_of(b) == m);
        let who = match o {
            None if v.dealer.is_some() => "sold to a dealer".to_string(),
            None => "no owner".to_string(),
            Some(c) => {
                let tie = if part(c.work) { "staff" } else if part(c.home) { "lives here" } else if far(c.home).is_some_and(|d| d < 400.0) { "home < 400 m" } else if far(c.work).is_some_and(|d| d < 400.0) { "work < 400 m" } else { "far from home and work" };
                let now = if part(c.inside) { "inside" } else if c.inside.is_some() && c.inside == c.home { "at home" } else if c.inside.is_some() && c.inside == c.work { "at work" } else if c.inside.is_some() { "in another building" } else { "outdoors" };
                format!("{tie}, {now}{}{}", if v.spare { ", spare" } else { "" }, if c.car != Some(vid) { ", not their everyday car" } else { "" })
            }
        };
        let h = (w.clock.tick.saturating_sub(s.since)) as f32 / 60.0;
        let e = by.entry(format!("{:?} | {who}", s.kind)).or_default();
        e.0 += 1;
        e.1 += h;
        if shown < 12 && h > 24.0 {
            shown += 1;
            println!("    e.g. {vid:?} of {:?} at {m:?} for {h:.0} h: home {:?} m, work {:?} m, doing {:?}", v.owner, o.and_then(|c| far(c.home)), o.and_then(|c| far(c.work)), o.map(|c| format!("{:?}", c.activity).chars().take(70).collect::<String>()));
        }
    }
    for (k, (n, h)) in by {
        println!("    {n:4} {k}: {:.1} h each", h / n as f32);
    }
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let mut w = World::read_save(&args[1]).expect("load");
    let hours: u64 = args.get(2).and_then(|s| s.parse().ok()).unwrap_or(24);
    let mut minds = nd_minds::RuleBasedMind::default();
    let malls: Vec<BuildingId> = w.buildings.iter().filter(|(_, b)| b.plot.form.is_some_and(|f| f.is_mall()) && !b.is_tenant()).map(|(id, _)| id).collect();
    for &m in &malls {
        let b = &w.buildings[m];
        let t = w.tenants_of(m);
        let open = t.iter().filter(|t| w.buildings[**t].business().is_some_and(|z| !z.closed)).count();
        let cap: u32 = t.iter().map(|t| w.buildings[*t].parking_capacity as u32).sum();
        println!("{:?} {:?} spaces {} used {} to let {} fee {:.1} | shops {} open {} (own spaces {}) | main business {:?}", m, b.plot.form, b.parking_capacity, b.parking_used, w.spaces_to_let(m), w.parking_fee_at(m), t.len(), open, cap, b.business().map(|z| (z.kind, z.closed)));
    }
    let start = w.clock.tick;
    // Arrivals by whether their car stands in the lot, near, or not driven.
    let mut seen: HashMap<CitizenId, BuildingId> = HashMap::new();
    let (mut arr_m, mut arr_s) = ([0u32; 4], [0u32; 4]);
    let mut left: std::collections::BTreeMap<String, u32> = Default::default();
    while w.clock.tick < start + hours * 60 {
        let mut host: HashMap<BuildingId, BuildingId> = HashMap::new();
        if (w.clock.tick - start) % 60 == 0 {
            let (mut cap, mut used) = (0u32, 0u32);
            for &m in &malls {
                if let Some(b) = w.buildings.get(m) {
                    cap += b.parking_capacity as u32;
                    used += b.parking_used as u32;
                }
            }
            let shops: HashSet<BuildingId> = malls.iter().flat_map(|m| w.tenants_of(*m)).chain(malls.iter().copied()).collect();
            let inside: Vec<_> = w.citizens.values().filter(|c| c.inside.is_some_and(|b| shops.contains(&b))).collect();
            let staff = inside.iter().filter(|c| c.work == c.inside).count();
            let own = inside.iter().filter(|c| c.owns_car).count();
            let sold: Vec<f32> = w.vehicles.cars.values().filter(|c| c.dealer.is_some() && c.spot().is_some_and(|s| s.kind != nd_sim::vehicle::ParkKind::Dealer)).map(|c| (w.clock.tick - c.since) as f32 / 1440.0).collect();
            let full = malls.iter().filter(|m| w.buildings.get(**m).is_some_and(|b| b.parking_capacity > 0 && b.parking_free() == 0)).count();
            println!("   sold cars waiting to be fetched {} ({:.1} days each, {:.0} at most; sold today {}); malls with a full lot {full}", sold.len(), sold.iter().sum::<f32>() / sold.len().max(1) as f32, sold.iter().copied().fold(0.0, f32::max), w.vehicles.stats.sold_today);
            let mut kinds: std::collections::BTreeMap<String, (u32, u32)> = Default::default();
            for c in w.vehicles.cars.values().filter(|c| c.dealer.is_some()) {
                let k = c.spot().map_or("on the road".to_string(), |s| format!("{:?}{}{}", s.kind, if s.booted { " clamped" } else { "" }, if s.building.is_none() && s.kind == nd_sim::vehicle::ParkKind::Pound { " out of town" } else { "" }));
                let e = kinds.entry(k).or_default();
                e.0 += 1;
                e.1 += (w.clock.tick - c.since > 5 * 1440) as u32;
            }
            println!("   dealers' cars (over 5 days) {kinds:?}; left the city: {:?}", w.vehicles.stats);
            if matches!(w.clock.hour(), 4 | 14) {
                whose(&w, &malls);
            }
            println!("{:02}:{:02} in lots {used}/{cap} | inside {} (staff {staff}, car owners {own})", w.clock.hour(), w.clock.minute_of_day() % 60, inside.len());
        }
        w.tick(&mut minds);
        w.drain_events();
        for &m in &malls {
            host.insert(m, m);
            for t in w.tenants_of(m) {
                host.insert(t, m);
            }
        }
        let now: Vec<(CitizenId, BuildingId)> = w.citizens.iter().filter_map(|(id, c)| c.inside.filter(|b| host.contains_key(b)).map(|b| (id, b))).collect();
        // Who leaves a mall with their car in its lot: by what, and why not by car.
        for (&id, &b) in seen.iter() {
            let Some(c) = w.citizens.get(id).filter(|c| c.inside != Some(b)) else { continue };
            let Some(&m) = host.get(&b) else { continue };
            let spot = c.car.and_then(|v| w.vehicles.cars.get(v)).map(|v| v.place);
            let what = match spot {
                Some(CarPlace::Parked(s)) if s.building == Some(m) => match (&c.activity, c.to_car.is_some()) {
                    (_, true) => "to the car".to_string(),
                    (nd_sim::citizens::Activity::Traveling { purpose, .. }, _) => {
                        let home = c.home.and_then(|h| w.building_entrance(h)).map_or(0.0, |h| h.distance(s.pos));
                        format!("{purpose:?} by {:?}, car {} from the door, home {}", c.commute.mode, if s.pos.distance(w.building_entrance(m).unwrap_or(s.pos)) > 100.0 { "over 100 m" } else { "near" }, if home < 400.0 { "near" } else { "far" })
                    }
                    (a, _) => format!("{a:?}").chars().take(12).collect(),
                },
                Some(CarPlace::Driving(_)) => "drives off".to_string(),
                _ => continue,
            };
            *left.entry(what).or_default() += 1;
        }
        let mut next = HashMap::new();
        for (id, b) in now {
            next.insert(id, b);
            if seen.get(&id) == Some(&b) || w.clock.tick == start + 1 {
                continue;
            }
            let c = &w.citizens[id];
            let m = host[&b];
            let how = match c.car.and_then(|v| w.vehicles.cars.get(v)).map(|v| &v.place) {
                Some(CarPlace::Parked(s)) if s.building == Some(m) => 0,
                Some(CarPlace::Parked(s)) if w.building_entrance(m).is_some_and(|e| e.distance(s.pos) < 400.0) && c.home.and_then(|h| w.building_entrance(h)).is_none_or(|h| h.distance(s.pos) > 400.0) => 1,
                Some(_) => 2,
                None => 3,
            };
            if b == m { arr_m[how] += 1 } else { arr_s[how] += 1 }
        }
        seen = next;
    }
    for (k, n) in left {
        println!("  left a mall with the car in its lot: {n:4} {k}");
    }
    println!("arrivals [car in the mall's lot, car parked elsewhere within 400 m, car left behind, no car]: mall's main shop {arr_m:?}, rented shops {arr_s:?}");
}
