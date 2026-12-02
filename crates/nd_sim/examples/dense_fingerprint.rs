//! [r25-dense] Load a save, run it `days` game days and print the world's
//! fingerprint with the block density count left out (`Pressure::blocks`
//! is not written while empty), so a build that only adds the count can
//! be checked to simulate the same city.
//! `cargo run --profile fast -p nd_sim --example dense_fingerprint -- <save.ron> [days]`

use nd_minds::RuleBasedMind;
use nd_sim::World;

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let days: u64 = args.get(2).and_then(|s| s.parse().ok()).unwrap_or(1);
    let mut w = World::from_save_bytes(&std::fs::read(&args[1]).unwrap()).expect("load");
    let mut m = RuleBasedMind::default();
    let end = w.clock.day() + days;
    while w.clock.day() < end {
        w.tick(&mut m);
        w.events.clear();
    }
    let mut w = w;
    clear_blocks(&mut w);
    let (h, n) = w.fingerprint().expect("fingerprint");
    println!("day {} pop {} treasury {:.0} fingerprint {h:016x} ({n} bytes)", w.clock.day(), w.citizens.len(), w.economy.treasury);
}

/// The count, cleared (an older build has none: this line is taken out
/// to build it there).
fn clear_blocks(w: &mut World) {
    w.estate.pressure.blocks.clear(); // BLOCKS_CLEAR
}
