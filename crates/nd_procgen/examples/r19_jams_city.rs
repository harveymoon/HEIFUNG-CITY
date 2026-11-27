//! [r19-jams] Write a generated city to a save, for `r19_jams_probe`.
//!
//! cargo run --profile fast -p nd_procgen --example r19_jams_city -- out.ron [preset] [seed]
//! (preset: grid, coast, oldtown, twin, perfect)

use nd_procgen::citygen::{generate_world, CityPreset};

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let out = args.get(1).expect("out path");
    let preset = match args.get(2).map(String::as_str).unwrap_or("oldtown") {
        "grid" => CityPreset::GridPlaza,
        "coast" => CityPreset::CoastalRiver,
        "twin" => CityPreset::TwinCentres,
        "perfect" => CityPreset::PerfectCity,
        _ => CityPreset::OldTown,
    };
    let seed: u64 = args.get(3).and_then(|s| s.parse().ok()).unwrap_or(2);
    let (w, _, _) = generate_world(preset, seed);
    w.write_ron_gz(std::fs::File::create(out).expect("create")).expect("save");
    println!("{preset:?} seed {seed}: {} lots, saved {out}", w.lots.len());
}
