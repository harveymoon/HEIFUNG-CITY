//! [r25-dense fix pass] A holdout for the camera: from a saved city, order
//! a skyscraper (not forced: the households must agree, answer 6) near
//! each of the city's tower sites in turn, on a copy, until one block
//! refuses and the tower rises round it; top the tower out and save that
//! city. No holdout happened in 30 game days on either of Harvey's cities
//! (one in several dozen tower starts on a full block), so the picture
//! needs one ordered. Not part of the game.
//! `cargo run --profile fast -p nd_sim --example dense_holdout -- <save.ron> <out.ron> [height]`
use nd_sim::TowerOrder;
use nd_sim::World;

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let height: f32 = args.get(3).and_then(|s| s.parse().ok()).unwrap_or(200.0);
    let base = World::from_save_bytes(&std::fs::read(&args[1]).unwrap()).expect("load");
    let sites = base.tower_sites(false);
    println!("day {}: {} tower sites", base.clock.day(), sites.len());
    let (mut tries, mut built) = (0, 0);
    for s in sites.iter().take(400) {
        let p = base.lots[s.lot].center;
        let mut w = base.clone();
        for d in &mut w.skyline.developers {
            d.capital = d.capital.max(5e9);
        }
        tries += 1;
        let Ok(bid) = w.start_tower(TowerOrder { height: Some(height), near: Some(p), force: false, design: None }) else { continue };
        built += 1;
        let Some((hold, _)) = w.estate.holdouts.iter().map(|(h, x)| (*h, *x)).find(|(_, x)| x.tower == bid) else { continue };
        let hp = w.lots[w.buildings[hold].lot].center;
        let tp = w.lots[w.buildings[bid].lot].center;
        println!(
            "holdout after {tries} orders ({built} towers started): '{}' ({} floors, {} households) at ({:.0}, {:.0}) beside '{}' at ({:.0}, {:.0}), sells day {}",
            w.buildings[hold].name,
            w.buildings[hold].floors,
            w.buildings[hold].households.len(),
            hp.x,
            hp.y,
            w.buildings[bid].name,
            tp.x,
            tp.y,
            w.estate.holdouts[&hold].sell_day + 1
        );
        w.finish_towers();
        let f = std::fs::File::create(&args[2]).expect("create");
        w.write_ron_gz(std::io::BufWriter::new(f)).expect("write");
        println!("saved {}", args[2]);
        return;
    }
    println!("no holdout in {tries} orders ({built} towers started)");
}
