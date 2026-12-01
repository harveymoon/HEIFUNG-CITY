//! [r23-life] Runs a saved city for some game days headless and prints,
//! after each day, the life cycle's numbers: population, households, the
//! age pyramid, births, deaths (by cause), grown children moving out,
//! couples, coming of age, retiring, the workforce and the treasury.
//! `ND_LIFE=0` turns the life cycle off for a before/after on the same
//! build.
//! `cargo run --profile fast -p nd_sim --example life_probe -- <save.ron> [days]`

use nd_minds::RuleBasedMind;
use nd_sim::citizens::LifeStage;
use nd_sim::World;
use std::time::Instant;

fn line(w: &World, label: &str, secs: f32) {
    let adults = w.citizens.values().filter(|c| c.stage() == LifeStage::Adult).count();
    let working = w.citizens.values().filter(|c| c.work.is_some()).count();
    let children = w.citizens.values().filter(|c| c.stage() == LifeStage::Child).count();
    let retirees = w.citizens.values().filter(|c| c.stage() == LifeStage::Retiree).count();
    let free_homes: u32 = w.buildings.values().map(|b| b.free_homes() as u32).sum();
    let homeless = w.households.values().filter(|h| h.home.is_none()).count();
    let l = &w.society.life.yesterday;
    let p = w.age_pyramid();
    println!(
        "{label}: pop {} hh {} homeless-hh {} free-homes {} | children {children} adults {adults} working {working} retirees {retirees} | born {} died {} (natural {} untreated {} late {}) moved-out {} no-home {} couples {} of-age {} graduated {} retired {} orphans {} | emigrated-total {} | treasury {:.0} | pyramid {:?} | {secs:.0}s",
        w.citizens.len(),
        w.households.len(),
        homeless,
        free_homes,
        l.births,
        l.deaths_total(),
        l.deaths[0],
        l.deaths[1],
        l.deaths[2],
        l.moved_out,
        l.no_home,
        l.couples,
        l.came_of_age,
        l.graduated,
        l.retired,
        l.orphans_left,
        w.economy.emigrated_total,
        w.economy.treasury,
        p,
    );
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let days: u64 = args.get(2).and_then(|s| s.parse().ok()).unwrap_or(1);
    let mut w = World::from_save_bytes(&std::fs::read(&args[1]).unwrap()).expect("load");
    if std::env::var("ND_LIFE").as_deref() == Ok("0") {
        w.config.life = false;
    }
    let mut m = RuleBasedMind::default();
    println!("start day {} life {}", w.clock.day() + 1, w.config.life);
    line(&w, "day 0", 0.0);
    for d in 1..=days {
        let t0 = Instant::now();
        for _ in 0..1440 {
            w.tick(&mut m);
        }
        line(&w, &format!("day {d}"), t0.elapsed().as_secs_f32());
    }
    let t = &w.society.life.total;
    println!(
        "total: born {} died {} (natural {} untreated {} late {}) moved-out {} couples {} of-age {} retired {} orphans {} no-home {}",
        t.births,
        t.deaths_total(),
        t.deaths[0],
        t.deaths[1],
        t.deaths[2],
        t.moved_out,
        t.couples,
        t.came_of_age,
        t.retired,
        t.orphans_left,
        t.no_home
    );
}
