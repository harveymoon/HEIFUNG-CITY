//! [sc-vehicles] Runs a saved city for some game days headless and prints,
//! after each day, the numbers a traffic change could move: population,
//! treasury, trips by mode, vehicles on the road and how many stand still,
//! the long ones among them, and a hash of the saved world.
//! `cargo run --profile fast -p nd_sim --example day_run_probe -- <save.ron> [days]`

use nd_minds::RuleBasedMind;
use nd_sim::citizens::TripMode;
use nd_sim::World;
use std::time::Instant;

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let days: u64 = args.get(2).and_then(|s| s.parse().ok()).unwrap_or(1);
    let mut w = World::from_ron(&std::fs::read_to_string(&args[1]).unwrap()).expect("load");
    let mut m = RuleBasedMind::default();
    for d in 1..=days {
        let t0 = Instant::now();
        let mut stood = 0u64;
        let mut samples = 0u64;
        for k in 0..1440 {
            w.tick(&mut m);
            if k % 60 == 0 {
                samples += w.traffic.cars.len() as u64;
                stood += w.traffic.cars.values().filter(|c| c.v < 0.5).count() as u64;
            }
        }
        let s = &w.vehicles.stats;
        let y = |t: TripMode| s.trips_yesterday[t.index()];
        let long = w.traffic.cars.values().filter(|c| c.length() > 10.0).count();
        let semis = w.traffic.cars.values().filter(|c| c.model.body == nd_sim::BodyType::Semi).count();
        println!(
            "day {d}: population {} treasury {:.0} trips car {} bus {} taxi {} walk {} bike {} | on road {} (long {} semis {}) standing {:.1}% (hourly samples) | world {:016x} | {:.0}s",
            w.citizens.len(),
            w.economy.treasury,
            y(TripMode::Car),
            y(TripMode::Bus),
            y(TripMode::Taxi),
            y(TripMode::Walk),
            y(TripMode::Bike),
            w.traffic.cars.len(),
            long,
            semis,
            100.0 * stood as f64 / samples.max(1) as f64,
            nd_sim::hash::fnv_bytes(w.to_ron().unwrap().bytes()),
            t0.elapsed().as_secs_f32()
        );
    }
}
