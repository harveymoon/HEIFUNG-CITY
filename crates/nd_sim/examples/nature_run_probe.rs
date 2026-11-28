//! [r19-nature] A run on a save: people, treasury, parks and nature park
//! lots at the start and after `days`. Not part of the game.
//!
//! cargo run --profile fast -p nd_sim --example nature_run_probe -- <save.ron> [days]
use nd_minds::RuleBasedMind;
use nd_sim::{LandUse, World};

fn parks(w: &World) -> String {
    let park_lots = w.lots.values().filter(|l| l.land_use == LandUse::Park).count();
    let built = w.lots.values().filter(|l| l.land_use == LandUse::Park && l.building.is_some()).count();
    let nature = w.lots.values().filter(|l| l.shore.nature).count();
    let nature_built = w.lots.values().filter(|l| l.shore.nature && l.building.is_some()).count();
    let visits: u32 = w.parks.parks.values().map(|s| s.visits_yesterday).sum();
    format!("park lots {park_lots} (built {built}), nature lots {nature} (built {nature_built}), parks {}, park visits yesterday {visits}", w.parks.parks.len())
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let mut w = World::read_save(&args[1]).expect("load");
    let days: u64 = args.get(2).and_then(|s| s.parse().ok()).unwrap_or(2);
    let (pop0, cash0) = (w.citizens.len(), w.economy.treasury);
    println!("start day {} {:02}:00: people {pop0}, treasury {cash0:.0}; {}", w.clock.day() + 1, w.clock.hour(), parks(&w));
    let mut minds = RuleBasedMind::default();
    for _ in 0..days * 1440 {
        w.tick(&mut minds);
    }
    println!("after {days} days: people {} ({:+}), treasury {:.0} ({:+.0}); {}", w.citizens.len(), w.citizens.len() as i64 - pop0 as i64, w.economy.treasury, w.economy.treasury - cash0, parks(&w));
}
