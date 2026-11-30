//! [sc-cross] One game day (or more) of a saved city, headless, printing
//! what the cross-lane scale fixes could move: population, treasury, trips
//! by mode, private boat trips, the ships out by kind, the freight and
//! ferry figures, and a hash of the saved world.
//! `cargo run --profile fast -p nd_sim --example scale_cross_day -- <save.ron> [days]`

use nd_minds::RuleBasedMind;
use nd_sim::citizens::TripMode;
use nd_sim::World;
use std::collections::BTreeMap;

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let days: u64 = args.get(2).and_then(|s| s.parse().ok()).unwrap_or(1);
    let mut w = World::from_save_bytes(&std::fs::read(&args[1]).unwrap()).expect("load");
    let mut m = RuleBasedMind::default();
    for d in 1..=days {
        let t0 = std::time::Instant::now();
        let mut ships: BTreeMap<String, std::collections::BTreeSet<String>> = BTreeMap::new();
        for _ in 0..1440 {
            w.tick(&mut m);
            for (id, s) in w.ports.ships.iter() {
                ships.entry(format!("{:?}", s.kind)).or_default().insert(format!("{id:?}"));
            }
        }
        let s = &w.vehicles.stats;
        let y = |t: TripMode| s.trips_yesterday[t.index()];
        let ships: Vec<String> = ships.iter().map(|(k, v)| format!("{k} {}", v.len())).collect();
        println!(
            "day {d}: population {} treasury {:.0} trips car {} bus {} taxi {} walk {} bike {} | boat trips {} | ships {} | ferry riders today {} | world {:016x} | {:.0}s",
            w.citizens.len(),
            w.economy.treasury,
            y(TripMode::Car),
            y(TripMode::Bus),
            y(TripMode::Taxi),
            y(TripMode::Walk),
            y(TripMode::Bike),
            w.boats.trips_yesterday,
            ships.join(", "),
            w.ports.stats.ferry_riders_today,
            nd_sim::hash::fnv_bytes(w.to_ron().unwrap().bytes()),
            t0.elapsed().as_secs_f32()
        );
    }
}
