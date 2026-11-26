//! [r18-ferries] A day (or more) on a copy of a city, for the islands and
//! ferries before/after: population, treasury, ferry crossings (residents,
//! riders, cars, lorries), island trips, waits on the piers (timed), the
//! car queues at the ramps, extra sailings and what they cost, emergency
//! units across the water.
//!
//! `r18_ferries_probe <save.ron> [days]`; `ND_SAVE_OUT=<path>` writes the
//! city after the run. Not part of the game.
use nd_minds::{HybridMind, MockBackend};
use nd_sim::transit::TransitLeg;
use nd_sim::{Activity, World};

fn waits(w: &World) -> String {
    let mut out = Vec::new();
    for p in w.ports.ports.values().filter(|p| p.kind.is_ferry()) {
        let Some(b) = p.building else { continue };
        let name = w.buildings.get(b).map_or("?".to_string(), |x| x.name.clone());
        let tl = &p.timeline;
        let (boarded, mean, missed, runs) = tl.totals(true);
        let timed: u32 = tl.day(true).iter().map(|s| s.timed).sum();
        out.push(format!("{name}: boarded {boarded} (timed {timed}) mean wait {:?} missed {missed} runs {runs}", mean.map(|m| (m * 10.0).round() / 10.0)));
    }
    out.join("; ")
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let mut w = World::read_save(&args[1]).expect("load");
    let days: u64 = args.get(2).and_then(|s| s.parse().ok()).unwrap_or(1);
    w.refresh_connectivity();
    println!("day {} {:02}:{:02} pop {} treasury {:.0}", w.clock.day(), w.clock.hour(), w.clock.minute_of_day() % 60, w.citizens.len(), w.economy.treasury);
    let name = |w: &World, b: nd_sim::BuildingId| w.buildings.get(b).map_or("?".to_string(), |x| x.name.clone());
    for l in &w.ports.links {
        println!("  crossing {} <-> {}: {:.0} m{}", name(&w, l.a), name(&w, l.b), l.metres, if l.cars { ", car ferry" } else { "" });
    }
    for i in w.islands() {
        println!("  island '{}': {} buildings, {} live, {} work, car ferry {}", i.name, i.buildings, i.residents, i.workers, i.car_ferry);
    }
    println!("  stranded areas {}", w.stranded_areas().len());
    let mut minds = HybridMind::new(Box::new(MockBackend::default()));
    for _ in 0..days {
        let t0 = w.economy.treasury;
        let mut peak_pier = 0usize;
        let mut stats = None;
        let mut services = None;
        // ND_STOP_LANES=n: stop (and save, with ND_SAVE_OUT) once n vehicles stand in the lanes.
        let stop: Option<usize> = std::env::var("ND_STOP_LANES").ok().and_then(|s| s.parse().ok());
        for k in 0..1440u32 {
            w.tick(&mut minds);
            if stop.is_some_and(|n| w.ports.car_queue.iter().filter(|q| !q.aboard).count() >= n) {
                let at: Vec<String> = w.ports.car_queue.iter().filter(|q| !q.aboard).map(|q| w.buildings.get(q.at).map_or("?".into(), |b| b.name.clone())).collect();
                println!("lanes full enough after {} ticks at {:02}:{:02}: {:?}", k + 1, w.clock.hour(), w.clock.minute_of_day() % 60, at);
                if let Ok(out) = std::env::var("ND_SAVE_OUT") {
                    std::fs::write(&out, w.to_ron().unwrap()).unwrap();
                    println!("saved {out}");
                }
                return;
            }
            if w.clock.minute_of_day() % 15 == 0 {
                let pier = w.citizens.values().filter(|c| matches!(c.activity, Activity::Waiting { .. }) && matches!(c.transit.map(|t| t.leg), Some(TransitLeg::Ferry { .. }))).count();
                peak_pier = peak_pier.max(pier);
            }
            if w.clock.minute_of_day() == 1439 {
                stats = Some(w.ports.stats.clone());
                services = Some(w.services.stats.clone());
            }
        }
        let s = stats.unwrap_or_default();
        let sv = services.unwrap_or_default();
        println!(
            "day {} pop {} treasury {:.0} (day {:+.0}) | residents crossing {} ferry riders {} fares {:.0} cars ferried {} loads {} lorries {} missed last boat {} moved off {} quit {} | pier peak {} | unreachable 911 {} mutual aid {}",
            w.clock.day(),
            w.citizens.len(),
            w.economy.treasury,
            w.economy.treasury - t0,
            s.own_trips_today,
            s.ferry_riders_today,
            s.ferry_fares_today,
            s.cars_ferried_today,
            s.loads_ferried_today,
            s.lorries_ferried_today,
            s.missed_last_boat_today,
            s.islanders_moved_off_today,
            s.island_jobs_quit_today,
            peak_pier,
            sv.unreachable_today,
            sv.mutual_aid_today,
        );
        println!("  waits (yesterday): {}", waits(&w));
        r18_extra(&w);
    }
    if let Ok(out) = std::env::var("ND_SAVE_OUT") {
        std::fs::write(&out, w.to_ron().unwrap()).unwrap();
        println!("saved {out}");
    }
}

/// The new figures (after the change only).
fn r18_extra(w: &World) {
    let s = &w.ports.stats;
    println!(
        "  r18: resident cars ferried {} units ferried {} lanes peak {} car wait min {} (mean {:.1}) extra sailings {} cost {:.0} changes {} | in lanes now {} aboard {} bound {} units to ramp {}",
        s.resident_cars_ferried_today,
        s.units_ferried_today,
        s.car_queue_peak_today,
        s.car_wait_min_today,
        s.car_wait_min_today as f32 / (s.resident_cars_ferried_today + s.units_ferried_today).max(1) as f32,
        s.extra_sailings_today,
        s.extra_sailing_cost_today,
        s.changes_today,
        w.ports.car_queue.iter().filter(|q| !q.aboard).count(),
        w.ports.car_queue.iter().filter(|q| q.aboard).count(),
        w.ports.car_bound.len(),
        w.ports.ramp_units.len(),
    );
    let net = w.water_net();
    for p in w.ports.ports.values().filter(|p| p.kind.is_ferry()) {
        let Some(b) = p.building else { continue };
        for i in w.line_infos(&net, b) {
            println!("    {} -> {}: next {:?} {:?} waiting {} cars {}", w.buildings[b].name, i.end_name, i.next_departure.map(|t| format!("{:02}:{:02}", (t % 1440) / 60, t % 60)), i.next_why, i.waiting, i.cars_waiting);
        }
    }
}
