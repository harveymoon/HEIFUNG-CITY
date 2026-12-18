//! [r18-parking] Parking on a save over `hours` (default 72): people,
//! treasury, mode share, stranded cars (beyond 320 m of owner and home) and
//! why they are there, how far from where the driver went each car parked,
//! how far owners walked or rode to their car, cars searching, parking used
//! and capacity by place (home and building spaces, paid lots by land-value
//! tier, kerbs), lots opened, back lots bought and alleys cut.
//!
//! cargo run --profile fast -p nd_sim --example r18_parking_probe -- save.ron [hours] [out.ron]

use nd_sim::citizens::TripMode;
use nd_sim::vehicle::{CarPlace, Errand, ParkKind, VehicleId};
use nd_sim::{Activity, CitizenId, Tier, World};
use std::collections::{HashMap, HashSet};

const MODES: [TripMode; 9] = [TripMode::Walk, TripMode::Bike, TripMode::Bus, TripMode::Train, TripMode::Car, TripMode::Subway, TripMode::Taxi, TripMode::Ferry, TripMode::Cable];
const REACH: f32 = 320.0;

fn share(n: &[u32]) -> String {
    let tot: u32 = MODES.iter().map(|m| n[m.index()]).sum();
    let mut s = format!("{tot} trips:");
    for m in MODES {
        let k = n[m.index()];
        if k > 0 {
            s += &format!(" {:?} {:.1}%", m, k as f64 * 100.0 / tot.max(1) as f64);
        }
    }
    s
}

fn q(v: &mut [f32], f: f32) -> f32 {
    v.sort_by(|a, b| a.total_cmp(b));
    v.get(((v.len() as f32 - 1.0) * f) as usize).copied().unwrap_or(0.0)
}

/// Far cars: beyond `REACH` of both owner and home, and why (from how far
/// from the driver's destination the car was parked, when it parked during
/// the run).
fn far(w: &World, parked_off: &HashMap<VehicleId, f32>) -> String {
    let (mut n, mut owners, mut hunt_far, mut left, mut before) = (0, 0, 0, 0, 0);
    let mut kinds: HashMap<&'static str, u32> = HashMap::new();
    let mut dist = Vec::new();
    for (_, c) in w.citizens.iter() {
        let Some(vid) = c.car.filter(|_| c.owns_car) else { continue };
        let Some(car) = w.vehicles.cars.get(vid) else { continue };
        owners += 1;
        let CarPlace::Parked(s) = car.place else { continue };
        if matches!(s.kind, ParkKind::Pound | ParkKind::Hooked | ParkKind::Dealer | ParkKind::Ferry) {
            continue;
        }
        let Some(door) = c.home.and_then(|h| w.building_entrance(h)) else { continue };
        if s.pos.distance(door) <= REACH || s.pos.distance(c.pos) <= REACH {
            continue;
        }
        n += 1;
        *kinds.entry(s.kind.label()).or_default() += 1;
        dist.push(s.pos.distance(door));
        match parked_off.get(&vid) {
            Some(d) if *d > REACH => hunt_far += 1,
            Some(_) => left += 1,
            None => before += 1,
        }
    }
    let mut k: Vec<_> = kinds.into_iter().collect();
    k.sort();
    format!(
        "stranded cars {n} of {owners} owners' (beyond {REACH} m of owner and home): {:?} | from home p50 {:.0} m p90 {:.0} m | parked far from the destination {hunt_far}, parked near it and not driven back {left}, parked before the run {before}",
        k,
        q(&mut dist.clone(), 0.5),
        q(&mut dist, 0.9)
    )
}

/// Spaces used / capacity: homes and buildings' own, paid lots by tier
/// (the city's apart), kerbs, and cars squeezed in.
fn spaces(w: &World) -> String {
    let (mut own_u, mut own_c) = (0u32, 0u32);
    let mut paid = [(0u32, 0u32, 0u32, 0.0f32); 3];
    let (mut city_u, mut city_c, mut city_n) = (0u32, 0u32, 0u32);
    for b in w.buildings.values() {
        if b.parking_capacity == 0 {
            continue;
        }
        if b.is_parking() {
            if b.city_parking {
                city_u += b.parking_used as u32;
                city_c += b.parking_capacity as u32;
                city_n += 1;
                continue;
            }
            let v = w.lots.get(b.lot).map_or(0.0, |l| w.land_value.at(l.center));
            let t = match Tier::for_land_value(v) {
                Tier::Low => 0,
                Tier::Mid => 1,
                Tier::High => 2,
            };
            paid[t].0 += b.parking_used as u32;
            paid[t].1 += b.parking_capacity as u32;
            paid[t].2 += 1;
            paid[t].3 += b.parking_price;
        } else {
            own_u += b.parking_used as u32;
            own_c += b.parking_capacity as u32;
        }
    }
    let (kc, on_street) = w.kerb_occupancy();
    let over = w.vehicles.cars.values().filter(|c| c.spot().is_some_and(|s| s.kind == ParkKind::Overflow)).count();
    let tier = |i: usize, name: &str| {
        let (u, c, n, p) = paid[i];
        format!("{name} {n} lots {u}/{c} fee {:.1}", if n > 0 { p / n as f32 } else { 0.0 })
    };
    format!(
        "spaces: homes and buildings {own_u}/{own_c} | paid: {}, {}, {} | city lots {city_n} {city_u}/{city_c} | legal kerb slots {kc}, cars on the street {on_street} of which squeezed in {over}",
        tier(0, "cheap ground"),
        tier(1, "mid"),
        tier(2, "downtown")
    )
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let src = args.get(1).cloned().expect("save path");
    let hours: u64 = args.get(2).and_then(|s| s.parse().ok()).unwrap_or(72);
    let mut w = World::read_save(&src).expect("load");
    let mut minds = nd_minds::RuleBasedMind::default();
    let start = w.clock.tick;
    let opened0 = w.economy.parking_opened_total;
    println!("loaded {src}: day {} {:02}:{:02} people {} treasury {:.0}", w.clock.day(), w.clock.hour(), w.clock.minute_of_day() % 60, w.citizens.len(), w.economy.treasury);
    let mut parked_off: HashMap<VehicleId, f32> = HashMap::new();
    println!("  {}", far(&w, &parked_off));
    println!("  {}", spaces(&w));
    homes(&w);
    let mut driving: HashSet<VehicleId> = w.vehicles.cars.iter().filter(|(_, c)| matches!(c.place, CarPlace::Driving(_))).map(|(id, _)| id).collect();
    let mut to_car: HashSet<CitizenId> = w.citizens.iter().filter(|(_, c)| c.to_car.is_some()).map(|(id, _)| id).collect();
    let mut park_d: Vec<f32> = Vec::new();
    let mut left_seen: HashSet<VehicleId> = HashSet::new();
    let mut left_why: HashMap<String, u32> = HashMap::new();
    let mut left_pain = (0.0f32, 0.0f32, 0.0f32, 0.0f32, 0.0f32, 0.0f32, 0.0f32);
    let mut walk_d: Vec<f32> = Vec::new();
    let mut far_from_home = 0u32;
    let (mut searching_sum, mut searching_n, mut searching_max) = (0u64, 0u64, 0usize);
    let (mut circled, mut search_s, mut parked) = (0u32, 0.0f32, [0u32; 4]);
    let mut total = [0u32; 16];
    let mut last = w.vehicles.stats.trips_today;
    let (mut last_circ, mut last_ss, mut last_p) = (w.vehicles.stats.circled_today, w.vehicles.stats.search_seconds_today, w.vehicles.stats.parked_today);
    let end = start + hours * 60;
    while w.clock.tick < end {
        w.tick(&mut minds);
        w.drain_events();
        let st = &w.vehicles.stats;
        let now = st.trips_today;
        for i in 0..now.len().min(16) {
            total[i] += if now[i] >= last[i] { now[i] - last[i] } else { now[i] };
        }
        last = now;
        circled += if st.circled_today >= last_circ { st.circled_today - last_circ } else { st.circled_today };
        last_circ = st.circled_today;
        search_s += if st.search_seconds_today >= last_ss { st.search_seconds_today - last_ss } else { st.search_seconds_today };
        last_ss = st.search_seconds_today;
        for i in 0..4 {
            parked[i] += if st.parked_today[i] >= last_p[i] { st.parked_today[i] - last_p[i] } else { st.parked_today[i] };
        }
        last_p = st.parked_today;
        // Cars that parked this tick: how far from where the driver went.
        let mut now_driving = HashSet::new();
        for (vid, car) in w.vehicles.cars.iter() {
            match car.place {
                CarPlace::Driving(_) => {
                    now_driving.insert(vid);
                    left_seen.remove(&vid);
                }
                CarPlace::Parked(s) if driving.contains(&vid) => {
                    if matches!(s.kind, ParkKind::Pound | ParkKind::Hooked | ParkKind::Dealer | ParkKind::Ferry) {
                        continue;
                    }
                    let Some(c) = w.citizens.get(car.owner) else { continue };
                    let to = match &c.activity {
                        Activity::Traveling { to: Some(b), .. } => w.building_entrance(*b),
                        _ => None,
                    };
                    let d = to.map_or(0.0, |t| t.distance(s.pos));
                    park_d.push(d);
                    parked_off.insert(vid, d);
                }
                _ => {}
            }
        }
        driving = now_driving;
        // Owners setting off to their car: how far it is.
        let mut now_to = HashSet::new();
        for (id, c) in w.citizens.iter() {
            let Some(tc) = c.to_car else { continue };
            now_to.insert(id);
            if !to_car.contains(&id) {
                if let Some(s) = w.vehicles.cars.get(tc.car).and_then(|v| v.spot()) {
                    let d = s.pos.distance(c.pos);
                    walk_d.push(d);
                    if d > REACH {
                        let from_home = c.home.and_then(|h| w.building_entrance(h)).is_some_and(|h| h.distance(c.pos) < 60.0);
                        if from_home {
                            far_from_home += 1;
                        }
                    }
                }
            }
        }
        to_car = now_to;
        // Cars parked near where the driver went, now left behind: how the
        // owner is getting about when first seen 320 m off it.
        if w.clock.tick % 5 == 0 {
            for (id, c) in w.citizens.iter() {
                let Some(vid) = c.car.filter(|_| c.owns_car) else { continue };
                if !parked_off.get(&vid).is_some_and(|d| *d <= REACH) || left_seen.contains(&vid) {
                    continue;
                }
                let Some(s) = w.vehicles.cars.get(vid).and_then(|v| v.spot()) else { continue };
                let Some(door) = c.home.and_then(|h| w.building_entrance(h)) else { continue };
                if s.pos.distance(door) <= REACH || s.pos.distance(c.pos) <= REACH {
                    continue;
                }
                left_seen.insert(vid);
                let what = match &c.activity {
                    Activity::Traveling { to, purpose, .. } => {
                        let home = *to == c.home;
                        let access = to.and_then(|b| w.buildings.get(b)).and_then(|b| w.lots.get(b.lot)).is_some_and(|l| l.car_segment.is_some());
                        format!("{:?} to {} {:?}{}{}", c.mode, if home { "home" } else { "elsewhere" }, purpose, if access { "" } else { " (no car access)" }, if c.drunk >= nd_sim::citizens::DRUNK { " drunk" } else { "" })
                    }
                    Activity::Riding { .. } | Activity::Waiting { .. } | Activity::OnTrain { .. } => "transit".to_string(),
                    Activity::Driving { .. } => "driving (a lift or another car)".to_string(),
                    a => format!("{a:?}").chars().take(12).collect(),
                };
                let what = if s.booted { format!("{what} [clamped]") } else { what };
                if what.starts_with("Bike to home") || what.starts_with("Walk to home") {
                    let p = &c.commute;
                    left_pain.0 += 1.0;
                    left_pain.1 += p.pain_of(TripMode::Car);
                    left_pain.2 += p.pain_of(TripMode::Bike);
                    left_pain.3 += p.parking_pain;
                    left_pain.4 += s.pos.distance(door);
                    left_pain.5 += c.drunk;
                    left_pain.6 += p.toll_avg;
                }
                *left_why.entry(what).or_default() += 1;
                let _ = id;
            }
        }
        if w.clock.tick % 10 == 0 {
            let n = w.traffic.cars.values().filter(|c| c.owned.is_some() && matches!(c.errand, Errand::Search { .. } | Errand::ToKerb | Errand::ToLot(_))).count();
            searching_sum += n as u64;
            searching_n += 1;
            searching_max = searching_max.max(n);
        }
        if (w.clock.tick - start) % 720 == 0 {
            println!("  +{:>2} h day {} {:02}:00 people {} treasury {:.0}", (w.clock.tick - start) / 60, w.clock.day(), w.clock.hour(), w.citizens.len(), w.economy.treasury);
            println!("        {}", far(&w, &parked_off));
            println!("        {}", spaces(&w));
            extra(&w);
        }
    }
    let far_parks = park_d.iter().filter(|d| **d > REACH).count();
    let far_walks = walk_d.iter().filter(|d| **d > REACH).count();
    println!("over {hours} h: {}", share(&total));
    println!(
        "  parked {} cars (home/building {} lot {} kerb {} squeezed {}): from the destination p50 {:.0} m p90 {:.0} m, beyond {REACH} m {far_parks} ({:.1}%)",
        park_d.len(),
        parked[0],
        parked[1],
        parked[2],
        parked[3],
        q(&mut park_d.clone(), 0.5),
        q(&mut park_d, 0.9),
        far_parks as f64 * 100.0 / park_d.len().max(1) as f64
    );
    println!(
        "  owners set off to their car {} times: p50 {:.0} m p90 {:.0} m, beyond {REACH} m (needing the 1 km reach) {far_walks} ({:.1}%)",
        walk_d.len(),
        q(&mut walk_d.clone(), 0.5),
        q(&mut walk_d, 0.9),
        far_walks as f64 * 100.0 / walk_d.len().max(1) as f64
    );
    println!("    of those beyond {REACH} m: setting off from home {far_from_home}, from elsewhere {}", far_walks as u32 - far_from_home.min(far_walks as u32));
    println!("  drivers circling {circled}, search {:.0} h in all, cars searching mean {:.1} max {searching_max}", search_s / 3600.0, searching_sum as f64 / searching_n.max(1) as f64);
    println!("  lots opened {}", w.economy.parking_opened_total - opened0);
    extra(&w);
    let mut lw: Vec<_> = left_why.into_iter().collect();
    lw.sort_by(|a, b| b.1.cmp(&a.1));
    println!("  cars left behind near where the driver went (owner first seen {REACH} m off): {}", lw.iter().take(14).map(|(k, n)| format!("{k}: {n}")).collect::<Vec<_>>().join(" | "));
    let n = left_pain.0.max(1.0);
    println!("  of those riding or walking home: {:.0}, mean car pain {:.2} bike pain {:.2} parking pain {:.2} car from home {:.0} m drunk {:.2} tolls {:.2}", left_pain.0, left_pain.1 / n, left_pain.2 / n, left_pain.3 / n, left_pain.4 / n, left_pain.5 / n, left_pain.6 / n);
    println!("end: day {} {:02}:{:02} people {} treasury {:.0}", w.clock.day(), w.clock.hour(), w.clock.minute_of_day() % 60, w.citizens.len(), w.economy.treasury);
    println!("  {}", far(&w, &parked_off));
    println!("  {}", spaces(&w));
    // A save of the end, for screenshots (gzipped RON, as the game writes).
    if let Some(out) = args.get(3) {
        let f = std::fs::File::create(out).expect("save file");
        w.write_ron_gz(std::io::BufWriter::new(f)).expect("saved");
        println!("saved {out}");
    }
}

/// What this branch adds: back lots, alleys, spaces let, the demand, and
/// car ownership in car-light neighbourhoods.
fn extra(w: &World) {
    let m = &w.vehicles.market;
    let s = &m.stats;
    println!(
        "  market: lots opened {} garages opened {} | back lots bought {} (on a bought-out plot {}) alleys cut {} (refused, would take others: {}) | missed yesterday {} | spaces let yesterday {} for {:.0} | cars in back-lot car parks yesterday {} | hot cells (3+ misses a day) {}",
        s.lots_opened_total, s.garages_opened_total, s.back_lots_total, s.plots_bought_out_total, s.alleys_total, s.alleys_refused_total, s.missed_yesterday, s.let_yesterday, s.let_fees_yesterday, s.back_lot_parked_yesterday, m.hot_cells(3.0).len()
    );
    let (mut cap, mut used) = (0u32, 0u32);
    for p in m.serves.keys() {
        if let Some(b) = w.buildings.get(*p) {
            cap += b.parking_capacity as u32;
            used += b.parking_used as u32;
        }
    }
    println!("  back-lot car parks: {} with {used}/{cap} spaces used", m.serves.len());
    // Why the demand opens no more: the worst cells' nearby fill and sites;
    // and the buildings missing enough for a back lot.
    let vacant: Vec<nd_sim::zoning::LotId> = w.lots.iter().filter(|(_, l)| l.building.is_none() && !l.landlocked).map(|(id, _)| id).collect();
    let hot = m.hot_cells(3.0);
    let (mut roomy, mut no_site, mut site) = (0, 0, 0);
    for (k, _) in hot.iter().take(20) {
        let at = nd_sim::parking_market::cell_center(*k);
        if w.parking_fill_near(at, 220.0).is_some_and(|f| f < 0.85) {
            roomy += 1;
        } else if w.parking_site_near(at, &vacant, false).is_none() {
            no_site += 1;
        } else {
            site += 1;
        }
    }
    let want: Vec<_> = m.missed_at.iter().filter(|(_, v)| **v >= 2.5).map(|(b, _)| *b).collect();
    let with_plot = want.iter().filter(|b| w.back_lot_for(**b).is_some()).count();
    let homes = want.iter().filter(|b| w.buildings.get(**b).is_some_and(|x| x.homes > 0)).count();
    println!("  demand: worst 20 cells: lots near with room {roomy}, no site {no_site}, a site {site} | buildings missing 2.5+ a day {} (homes {homes}), with a plot to buy {with_plot}", want.len());
    // Adults and car owners by how car-light home is.
    let mut by = [(0u32, 0u32, 0u32); 3];
    for c in w.citizens.values() {
        if c.age < 18 {
            continue;
        }
        let Some(p) = c.home.and_then(|h| w.building_entrance(h)) else { continue };
        let l = w.car_light_at(p);
        let i = if l >= 0.5 { 2 } else if l >= 0.2 { 1 } else { 0 };
        by[i].0 += 1;
        by[i].1 += c.owns_car as u32;
        by[i].2 += c.owns_bike as u32;
    }
    let pct = |a: u32, b: u32| a as f64 * 100.0 / b.max(1) as f64;
    println!(
        "  car-light: adults at home in neighbourhoods under 0.2 {} (cars {:.1}%, bikes {:.1}%), 0.2-0.5 {} (cars {:.1}%, bikes {:.1}%), 0.5+ {} (cars {:.1}%, bikes {:.1}%)",
        by[0].0, pct(by[0].1, by[0].0), pct(by[0].2, by[0].0), by[1].0, pct(by[1].1, by[1].0), pct(by[1].2, by[1].0), by[2].0, pct(by[2].1, by[2].0), pct(by[2].2, by[2].0)
    );
}

/// Car owners by their home: its tier, its own spaces (none, full, room),
/// and where their car stands.
fn homes(w: &World) {
    let mut m: std::collections::BTreeMap<String, u32> = Default::default();
    for (_, c) in w.citizens.iter() {
        let Some(vid) = c.car.filter(|_| c.owns_car) else { continue };
        let Some(h) = c.home.and_then(|h| w.buildings.get(h)) else { continue };
        let Some(car) = w.vehicles.cars.get(vid) else { continue };
        let kind = car.spot().map_or("driving", |s| s.kind.label());
        let room = if h.parking_capacity == 0 { "no spaces" } else if h.parking_free() == 0 { "full" } else { "room" };
        let access = w.lots.get(h.lot).is_some_and(|l| l.car_segment.is_some());
        *m.entry(format!("{:?} {room}{} -> {kind}", h.tier, if access { "" } else { " (no car access)" })).or_default() += 1;
    }
    for (k, n) in m {
        println!("    owners: {k}: {n}");
    }
}
