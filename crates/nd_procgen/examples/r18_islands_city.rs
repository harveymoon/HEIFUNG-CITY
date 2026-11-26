//! [r18-ferries] A test city on an island map, for trying the ferries: an
//! example city (as the game's `generate_city`) laid on a landscape preset,
//! grown for some days, saved. Lists the islands of the sea and the
//! stranded areas at the end.
//!
//! `r18_islands_city <city preset> <landscape preset> <seed> <days> <out.ron>`.
//! Not part of the game.
use nd_minds::{HybridMind, MockBackend};
use nd_procgen::citygen::{self, CityPreset};
use nd_sim::{LandscapeParams, World, WorldConfig};

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let preset = CityPreset::parse(args.get(1).map_or("coastal_river", |s| s)).expect("city preset");
    let land = match args.get(2).map_or("islands", |s| s.as_str()) {
        "coast" => nd_sim::landscape::LandscapePreset::Coast,
        "delta" => nd_sim::landscape::LandscapePreset::Delta,
        "river" => nd_sim::landscape::LandscapePreset::RiverValley,
        _ => nd_sim::landscape::LandscapePreset::Islands,
    };
    let seed: u64 = args.get(3).and_then(|s| s.parse().ok()).unwrap_or(1);
    let days: u64 = args.get(4).and_then(|s| s.parse().ok()).unwrap_or(3);
    let out = args.get(5).cloned().unwrap_or_else(|| "islands_city.ron".into());
    let params = LandscapeParams::preset(land, seed);
    let mut w = World::new(WorldConfig { landscape: params, ..WorldConfig::default() });
    w.economy.treasury = 400_000.0;
    w.drain_events();
    let plan = citygen::generate(preset, seed, &w.landscape);
    let laid = citygen::lay_city(&mut w, &plan);
    println!("{preset:?} on {land:?} seed {seed}: {} lots", laid.lots);
    let mut minds = HybridMind::new(Box::new(MockBackend::default()));
    for d in 0..days {
        for _ in 0..1440 {
            w.tick(&mut minds);
            w.drain_events();
        }
        println!("day {} pop {} buildings {} treasury {:.0}", d + 1, w.citizens.len(), w.buildings.len(), w.economy.treasury);
    }
    w.refresh_connectivity();
    if let Some(sea) = w.landscape.sea.as_ref() {
        for (k, poly) in sea.islands.iter().enumerate() {
            let c = poly.iter().copied().sum::<nd_sim::Vec2>() / poly.len() as f32;
            println!("sea island {k} at ({:.0},{:.0}) {} points", c.x, c.y, poly.len());
        }
    }
    for a in w.stranded_areas() {
        println!("stranded {:?} comp {}: {} (at {:.0},{:.0})", a.net, a.comp, a.describe(&w), a.center.x, a.center.y);
    }
    std::fs::write(&out, w.to_ron().unwrap()).unwrap();
    println!("saved {out}");
}
