//! [sc-cross] Where to look at the cross-lane scale fixes in a saved city:
//! shipping ports (centre, seaward), rail freight yards (platform ends),
//! airports, and the bridges over water with the lowest decks.
//! `cargo run --profile fast -p nd_sim --example cross_spots -- <save.ron>`

use nd_sim::World;

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let w = World::from_save_bytes(&std::fs::read(&args[1]).unwrap()).expect("load");
    for p in w.ports.ports.values() {
        println!("port {:?} centre ({:.0}, {:.0}) seaward ({:.2}, {:.2}) berth ({:.0}, {:.0})", p.kind, p.center.x, p.center.y, p.seaward.x, p.seaward.y, p.berth.x, p.berth.y);
    }
    for (id, b) in w.buildings.iter() {
        if let Some(r) = &b.rail {
            println!("rail {:?} building {id:?} platform ({:.0}, {:.0})-({:.0}, {:.0})", r.kind, r.platform[0].x, r.platform[0].y, r.platform[1].x, r.platform[1].y);
        }
    }
    for a in w.airports.airports.values() {
        println!("airport {:?} centre ({:.0}, {:.0})", a.size, a.center.x, a.center.y);
    }
}
