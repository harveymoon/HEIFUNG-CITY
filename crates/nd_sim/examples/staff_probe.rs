//! [r19-staff] Probe for job titles and truck drivers on a save: each day
//! (sampled at 23:59) population, treasury, unemployment, deals, lorries on
//! the road, vehicles standing over ten minutes, and the drivers' day
//! (lorries crewed by the firm's own driver, agency, loads held, waiting
//! now). Not part of the game.
//!
//! `staff_probe <save.ron> [days=1]`
use nd_minds::{HybridMind, MockBackend};
use nd_sim::World;

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let path = args.get(1).expect("save path");
    let days: u64 = args.get(2).and_then(|s| s.parse().ok()).unwrap_or(1);
    let text = std::fs::read(path).expect("read save");
    let mut w = World::from_save_bytes(&text).expect("load");
    let mut minds = HybridMind::new(Box::new(MockBackend::default()));
    println!("loaded: day {} pop {} treasury {:.0}", w.clock.day(), w.citizens.len(), w.economy.treasury);
    let roles = w.citizens.values().filter(|c| c.work.is_some() && c.role.is_some()).count(); // CREW
    let drivers = w.citizens.values().filter(|c| c.work.is_some() && c.role.is_some_and(|r| r.drives_trucks())).count(); // CREW
    println!("  workers with a role {roles}, truck drivers {drivers}"); // CREW
    let t0 = std::time::Instant::now();
    for _ in 0..days {
        let mut standing_peak = 0usize;
        let mut waiting_peak = 0usize; // CREW
        loop {
            w.tick(&mut minds);
            if w.clock.tick % 30 == 0 {
                let standing = w.traffic.cars.values().filter(|c| c.stalled > 600.0 && !c.bay).count();
                standing_peak = standing_peak.max(standing);
                waiting_peak = waiting_peak.max(w.loads_waiting_for_driver(None)); // CREW
                if std::env::var("STAFF_DIAG").is_ok() && w.clock.tick % 240 == 0 { diag(&w); } // CREW
            }
            if w.clock.minute_of_day() == 1439 {
                break;
            }
        }
        let e = &w.economy;
        let adults = w.citizens.values().filter(|c| c.can_work()).count().max(1);
        let idle = w.citizens.values().filter(|c| c.can_work() && c.work.is_none()).count();
        let lorries = w.traffic.cars.values().filter(|c| c.cargo.is_some() && !c.bay).count();
        let standing = w.traffic.cars.values().filter(|c| c.stalled > 600.0 && !c.bay).count();
        println!(
            "day {} pop {} treasury {:.0} unemployed {:.1}% deals {} imports {:.0} exports {:.0} lorries {} standing>10min {} (peak {}) [{:.0}s]",
            w.clock.day(),
            w.citizens.len(),
            e.treasury,
            idle as f32 * 100.0 / adults as f32,
            e.market.deals_today,
            e.market.imports_today,
            e.market.exports_today,
            lorries,
            standing,
            standing_peak,
            t0.elapsed().as_secs_f32()
        );
        let c = &w.economy.crews; // CREW
        let drivers = w.citizens.values().filter(|c| c.work.is_some() && c.role.is_some_and(|r| r.drives_trucks())).count(); // CREW
        println!("  drivers employed {drivers} | today crewed {} (covered {}) agency {} held {} (agency: waited {} unstaffed {} on_road {}) | waiting now {} (peak {waiting_peak}) | at the wheel now {} agency now {}", c.today.crewed, c.today.covered, c.today.agency, c.today.held, c.today.agency_waited, c.today.agency_unstaffed, c.today.agency_on_road, w.loads_waiting_for_driver(None), c.drivers.len(), c.agency.len()); // CREW
    }
}

/// Firms with loads held for a driver: their staff by state. // CREW
fn diag(w: &World) { // CREW
    use std::collections::BTreeMap; // CREW
    let mut firms: BTreeMap<nd_sim::BuildingId, usize> = BTreeMap::new(); // CREW
    for q in w.freight_queue.iter().filter(|q| q.held > 0) { *firms.entry(q.cargo.from).or_default() += 1; } // CREW
    let mut v: Vec<_> = firms.into_iter().collect(); // CREW
    v.sort_by_key(|x| std::cmp::Reverse(x.1)); // CREW
    println!("  {} held, {} firms, hour {}", v.iter().map(|x| x.1).sum::<usize>(), v.len(), w.clock.hour()); // CREW
    for (b, n) in v.iter().take(6) { // CREW
        let bld = &w.buildings[*b]; // CREW
        let mut st: BTreeMap<String, usize> = BTreeMap::new(); // CREW
        for c in bld.workers.iter().filter_map(|c| w.citizens.get(*c)) { // CREW
            let d = c.role.is_some_and(|r| r.drives_trucks()); // CREW
            let k = format!("{}{}{}", if d { "drv:" } else { "oth:" }, c.activity.label(), if c.inside == Some(*b) { "@in" } else { "" }); // CREW
            *st.entry(k).or_default() += 1; // CREW
        } // CREW
        println!("    {n} {} {:?} jobs {} workers {} {:?} hours {:?}", bld.name, w.workplace_of(*b), bld.jobs, bld.workers.len(), st, bld.shift_for(0)); // CREW
    } // CREW
} // CREW
