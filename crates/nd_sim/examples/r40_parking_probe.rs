//! [r40-parking] Parking over a few days, day by day: the hunts for a space
//! (how they end, the minutes, cars left in fallback spots and how far from
//! the door), drivers circling, parking businesses opened (where, garages),
//! residents of apartment buildings with shops parked at home at midnight,
//! people, treasury and tick times. Not part of the game.
//!
//! cargo run --profile fast -p nd_sim --features probes --example r40_parking_probe -- save.ron [days] [x0 y0 x1 y1]
use nd_minds::{HybridMind, MockBackend};
use nd_sim::traffic::CarId;
use nd_sim::vehicle::{Errand, ParkKind};
use nd_sim::{BuildingId, Vec2, VehicleId, World};
use std::collections::{BTreeSet, HashMap};
use std::time::Instant;

struct Hunt {
    vid: VehicleId,
    since: u64,
    target: Vec2,
}

fn q(v: &mut [f32], f: f32) -> f32 {
    if v.is_empty() {
        return 0.0;
    }
    v.sort_by(f32::total_cmp);
    v[((v.len() - 1) as f32 * f).round() as usize]
}

/// Residents parked at home in apartment buildings that rent out shops, the
/// other cars in their spaces, and the spaces.
fn residents_at_home(w: &World) -> (u32, u32, u32, u32) {
    let hosts: BTreeSet<BuildingId> = w.buildings.iter().filter(|(id, b)| b.homes > 0 && b.parking_capacity > 0 && !b.is_tenant() && !w.tenants_of(*id).is_empty()).map(|(id, _)| id).collect();
    let (mut res, mut other) = (0, 0);
    for v in w.vehicles.cars.values() {
        let Some(s) = v.spot() else { continue };
        let Some(b) = s.building.filter(|b| hosts.contains(b)) else { continue };
        if w.citizens.get(v.owner).and_then(|c| c.home).is_some_and(|h| w.host_of(h) == b) {
            res += 1;
        } else {
            other += 1;
        }
    }
    let cap = hosts.iter().map(|b| w.buildings[*b].parking_capacity as u32).sum();
    (res, other, hosts.len() as u32, cap)
}

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let days: u64 = a.get(2).and_then(|s| s.parse().ok()).unwrap_or(4);
    let area = if a.len() >= 7 { let n = |i: usize| a[i].parse::<f32>().unwrap(); Some((Vec2::new(n(3), n(4)), Vec2::new(n(5), n(6)))) } else { None };
    let inside = |p: Vec2| area.is_some_and(|(lo, hi)| p.x >= lo.x && p.y >= lo.y && p.x <= hi.x && p.y <= hi.y);
    let mut w = World::read_save(&a[1]).expect("load");
    let mut minds = HybridMind::new(Box::new(MockBackend::default()));
    println!("{}: day {} people {} treasury {:.0} cars {}", a[1], w.clock.day(), w.citizens.len(), w.economy.treasury, w.vehicles.cars.len());
    let (r, o, n, cap) = residents_at_home(&w);
    println!("  start: apartment buildings with shops {n} ({cap} spaces): residents parked at home {r}, others {o}");
    let mut known: BTreeSet<BuildingId> = w.buildings.iter().filter(|(_, b)| b.is_parking()).map(|(id, _)| id).collect();
    let mut floors: HashMap<BuildingId, u8> = w.buildings.iter().filter(|(_, b)| b.is_parking()).map(|(id, b)| (id, b.floors)).collect();
    let mut on: HashMap<CarId, Hunt> = HashMap::new();
    let mut all_times = Vec::new();
    let mut totals = [0f64; 8];
    for _ in 0..days {
        let mut times = Vec::new();
        let (mut ended, mut minutes, mut fallback, mut far_fallback, mut area_hunts, mut area_fallback) = (0u32, 0u64, 0u32, 0u32, 0u32, 0u32);
        let mut fb_walk = Vec::new();
        let mut fb_cells: std::collections::BTreeMap<(i32, i32), u32> = Default::default();
        let (mut parked, mut last_parked) = ([0u64; 4], w.vehicles.stats.parked_today);
        let (mut circled, mut last_circled) = (0u64, w.vehicles.stats.circled_today);
        let (mut search, mut last_search) = (0f64, w.vehicles.stats.search_seconds_today);
        let mut midnight = None;
        for _ in 0..1440 {
            let t0 = Instant::now();
            w.tick(&mut minds);
            times.push(t0.elapsed().as_secs_f32() * 1000.0);
            w.drain_events();
            let now = w.clock.tick;
            for (id, c) in w.traffic.cars.iter() {
                if !matches!(c.errand, Errand::Search { .. } | Errand::ToKerb | Errand::ToLot(_)) {
                    continue;
                }
                let Some(vid) = c.owned else { continue };
                on.entry(id).or_insert_with(|| {
                    let to = match w.citizens.get(c.citizen).map(|d| &d.activity) {
                        Some(nd_sim::citizens::Activity::Driving { to: Some(b), .. }) => w.building_entrance(*b),
                        _ => None,
                    };
                    Hunt { vid, since: now, target: to.unwrap_or(c.pos) }
                });
            }
            let done: Vec<CarId> = on.keys().copied().filter(|id| !w.traffic.cars.get(*id).is_some_and(|c| matches!(c.errand, Errand::Search { .. } | Errand::ToKerb | Errand::ToLot(_)))).collect();
            for id in done {
                let h = on.remove(&id).unwrap();
                let spot = w.vehicles.cars.get(h.vid).and_then(|c| c.spot().copied());
                ended += 1;
                minutes += now - h.since;
                let here = inside(h.target);
                area_hunts += here as u32;
                if let Some(s) = spot.filter(|s| s.kind == ParkKind::Overflow) {
                    fallback += 1;
                    let d = s.pos.distance(h.target);
                    fb_walk.push(d);
                    *fb_cells.entry(nd_sim::parking_market::cell_of(h.target)).or_default() += 1;
                    far_fallback += (d > 300.0) as u32;
                    area_fallback += here as u32;
                }
            }
            let s = &w.vehicles.stats;
            for k in 0..4 {
                let (x, y) = (s.parked_today[k] as u64, last_parked[k] as u64);
                parked[k] += if x >= y { x - y } else { x };
            }
            last_parked = s.parked_today;
            circled += if s.circled_today >= last_circled { (s.circled_today - last_circled) as u64 } else { s.circled_today as u64 };
            last_circled = s.circled_today;
            search += if s.search_seconds_today >= last_search { (s.search_seconds_today - last_search) as f64 } else { s.search_seconds_today as f64 };
            last_search = s.search_seconds_today;
            if now % 1440 == 0 {
                midnight = Some(residents_at_home(&w));
            }
        }
        let hunt_min = search / w.config.traffic_seconds_per_tick as f64 / parked.iter().sum::<u64>().max(1) as f64;
        println!("day {}: people {} treasury {:.0}; tick mean {:.2} p95 {:.1} max {:.1} ms", w.clock.day(), w.citizens.len(), w.economy.treasury, times.iter().sum::<f32>() / times.len() as f32, q(&mut times.clone(), 0.95), q(&mut times.clone(), 1.0));
        println!("  parked [own, lot, kerb, overflow] {parked:?}; circled {circled}; hunt {hunt_min:.2} clock min a parked car");
        println!("  hunts ended {ended} ({:.1} min each); left in a fallback spot {fallback} (over 300 m from the door {far_fallback}, median {:.0} m); in the area: hunts {area_hunts}, fallback {area_fallback}", minutes as f64 / ended.max(1) as f64, q(&mut fb_walk, 0.5));
        let mut cells: Vec<((i32, i32), u32)> = fb_cells.into_iter().collect();
        cells.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
        let spread = |min: u32| cells.iter().filter(|c| c.1 >= min).map(|c| c.1).sum::<u32>();
        println!("  fallback by 150 m cell: {} cells; in cells with 3+ {}, 6+ {}; worst {:?}", cells.len(), spread(3), spread(6), cells.iter().take(6).map(|(k, n)| (nd_sim::parking_market::cell_center(*k), *n)).collect::<Vec<_>>());
        if let Some((r, o, n, cap)) = midnight {
            println!("  midnight: apartment buildings with shops {n} ({cap} spaces): residents parked at home {r}, others {o}");
            totals[4] += r as f64;
        }
        for (id, b) in w.buildings.iter().filter(|(id, b)| b.is_parking() && !known.contains(id)) {
            let p = w.lots.get(b.lot).map_or(Vec2::ZERO, |l| l.center);
            println!("  opened {id:?} {} at ({:.0},{:.0}){}: {} floors, {} spaces, land {:.2}", b.name, p.x, p.y, if inside(p) { " IN THE AREA" } else { "" }, b.floors, b.parking_capacity, b.land_value);
        }
        for (id, b) in w.buildings.iter().filter(|(id, b)| b.is_parking() && known.contains(id) && b.floors > 0 && floors.get(id).is_some_and(|f| *f == 0)) {
            let p = w.lots.get(b.lot).map_or(Vec2::ZERO, |l| l.center);
            println!("  raised {id:?} {} at ({:.0},{:.0}){}: {} floors, {} spaces, land {:.2}", b.name, p.x, p.y, if inside(p) { " IN THE AREA" } else { "" }, b.floors, b.parking_capacity, b.land_value);
        }
        known = w.buildings.iter().filter(|(_, b)| b.is_parking()).map(|(id, _)| id).collect();
        floors = w.buildings.iter().filter(|(_, b)| b.is_parking()).map(|(id, b)| (id, b.floors)).collect();
        totals[0] += hunt_min;
        totals[1] += circled as f64;
        totals[2] += fallback as f64;
        totals[3] += ended as f64;
        totals[5] += far_fallback as f64;
        totals[6] += area_fallback as f64;
        totals[7] += area_hunts as f64;
        all_times.extend(times);
    }
    let st = &w.vehicles.market.stats;
    println!(
        "TOTAL {days} days: hunt {:.2} min/parked car (mean of days); circled {}; hunts {}; fallback {} (over 300 m {}); area hunts {} fallback {}; residents at home at midnight (sum) {}; lots opened {} garages opened {} raised {}; tick mean {:.2} p95 {:.1} max {:.1}; people {} treasury {:.0}",
        totals[0] / days as f64, totals[1], totals[3], totals[2], totals[5], totals[7], totals[6], totals[4], st.lots_opened_total, st.garages_opened_total, st.garages_raised_total,
        all_times.iter().sum::<f32>() / all_times.len().max(1) as f32, q(&mut all_times.clone(), 0.95), q(&mut all_times.clone(), 1.0), w.citizens.len(), w.economy.treasury
    );
}
