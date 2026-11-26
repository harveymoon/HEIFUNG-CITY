//! [r18-hunger] Probe: what a save remembers of its own past: each day's
//! population, imports and businesses (`history.days`), the people who
//! complained about food that day (`concerns.days`) and the mood at
//! midnight, so a reader can see when hunger began and how fast it grew.
//!
//! cargo run --profile fast -p nd_sim --example hunger_history -- saves/city.ron

use nd_sim::World;
use nd_sim::concerns::Concern;

fn main() {
    let src = std::env::args().nth(1).expect("save path");
    let w = World::read_save(&src).expect("load");
    let food = Concern::Food.index();
    let housing = Concern::Housing.index();
    let jobs = Concern::Jobs.index();
    println!("day | population | unhoused | employed | businesses | imports | food complaints | housing | jobs | mood");
    for d in &w.economy.history.days {
        let c = w.concerns.days.iter().find(|c| c.day as u32 == d.day);
        let (f, h, j) = c.map_or((0, 0, 0), |c| (c.counts.get(food).copied().unwrap_or(0), c.counts.get(housing).copied().unwrap_or(0), c.counts.get(jobs).copied().unwrap_or(0)));
        let mood = w.concerns.mood_days.iter().find(|m| (m.tick / 1440) as u32 == d.day).map_or(f32::NAN, |m| m.mean);
        println!("{:3} | {:6} | {:5} | {:6} | {:5} | {:8.0} | {:5} | {:5} | {:5} | {:.2}", d.day, d.population, d.unhoused, d.employed, d.businesses, d.imports, f, h, j, mood);
    }
    let cd: Vec<String> = w.concerns.days.iter().map(|c| format!("{}:{}", c.day, c.counts.get(food).copied().unwrap_or(0))).collect();
    println!("food complaints by concern day: {}", cd.join(" "));
    println!("emigrated by reason (hunger, rent, crime, homeless): {:?}", w.economy.emigrated_by);
    let ex = &w.concerns.examples[food];
    for e in ex.iter().rev().take(10) {
        println!("  day {} {:02}:{:02} {}: {}", e.tick / 1440, e.tick % 1440 / 60, e.tick % 60, e.name, e.text);
    }
}
