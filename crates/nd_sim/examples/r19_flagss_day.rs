//! [r19-flagsS] One day on a copy of a save: population, treasury, the
//! day's driving and the truck lots, using only APIs older than the branch
//! (so the same probe measures main and the branch). Not part of the game.
//!
//! cargo run --profile fast -p nd_sim --example r19_flagss_day -- <save.ron> [hours]

use nd_minds::{HybridMind, MockBackend};

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let mut w = nd_sim::World::read_save(&args[1]).expect("load");
    let hours: u64 = args.get(2).and_then(|s| s.parse().ok()).unwrap_or(24);
    let lots = |w: &nd_sim::World| w.buildings.values().filter(|b| b.business.as_ref().is_some_and(|z| z.kind == nd_sim::BusinessKind::FleetLot)).count();
    let (pop0, cash0, lots0) = (w.citizens.len(), w.economy.treasury, lots(&w));
    println!("start day {} {:02}:{:02} people {pop0} treasury {cash0:.0} fleet lots {lots0}", w.clock.day() + 1, w.clock.hour(), w.clock.minute_of_day() % 60);
    let mut minds = HybridMind::new(Box::new(MockBackend::default()));
    let t0 = std::time::Instant::now();
    let end = w.clock.tick + hours * 60;
    while w.clock.tick < end {
        w.tick(&mut minds);
    }
    println!(
        "after {hours} h ({:.0} s): day {} {:02}:{:02} people {pop0} -> {}, treasury {cash0:.0} -> {:.0}, fleet lots {lots0} -> {}",
        t0.elapsed().as_secs_f32(),
        w.clock.day() + 1,
        w.clock.hour(),
        w.clock.minute_of_day() % 60,
        w.citizens.len(),
        w.economy.treasury,
        lots(&w)
    );
    println!("crews yesterday {:?}", w.economy.crews.yesterday);
    println!("crews today {:?}", w.economy.crews.today);
}
