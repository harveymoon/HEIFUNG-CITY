//! [r19-housing] Homes and debt day by day on a saved city: homeless,
//! free homes by tier (and the cheapest rent), households in debt (retirees
//! only among them), population and treasury, at every midnight.
//!
//! `r19_housing_probe <save.ron> <days> [out.ron]`. Not part of the game.
use nd_sim::buildings::Tier;
use nd_minds::{HybridMind, MockBackend};
use nd_sim::zoning::LandUse;
use nd_sim::World;
use std::time::Instant;

fn line(w: &World, t0: &Instant) {
    let mut free = [0u32; 3];
    let mut cheapest = [f32::MAX; 3];
    let mut sites = [0u32; 3];
    for b in w.buildings.values() {
        if b.land_use != LandUse::Residential {
            continue;
        }
        let i = b.tier.index();
        if b.construction.is_some() {
            sites[i] += 1;
            continue;
        }
        if b.operating() && b.annex.is_none() && b.free_homes() > 0 {
            free[i] += b.free_homes() as u32;
            cheapest[i] = cheapest[i].min(b.rent);
        }
    }
    let homeless_hh: Vec<f32> = {
        let mut v: Vec<f32> = w
            .households
            .values()
            .filter(|h| h.home.is_none() && !h.members.is_empty())
            .map(|h| h.members.iter().filter_map(|m| w.citizens.get(*m)).map(|c| c.income).sum::<f32>())
            .collect();
        v.sort_by(|a, b| a.total_cmp(b));
        v
    };
    let med = homeless_hh.get(homeless_hh.len() / 2).copied().unwrap_or(0.0);
    let debt: Vec<_> = w.households.values().filter(|h| h.money < 0.0 && !h.members.is_empty()).collect();
    let retirees = debt.iter().filter(|h| h.members.iter().filter_map(|m| w.citizens.get(*m)).all(|c| c.age >= 67)).count();
    let mut money: Vec<f32> = debt.iter().map(|h| h.money).collect();
    money.sort_by(|a, b| a.total_cmp(b));
    let c = |x: f32| if x == f32::MAX { -1 } else { x as i32 };
    println!(
        "day {:>3} {} pop {:>6} hh {:>5} treasury {:>10.0} | homeless {:>5} ({} hh, median income {:.0}) | free L/M/H {}/{}/{} cheapest {}/{}/{} sites L/M/H {}/{}/{} | debt {} (retirees {}) median {:.0} min {:.0} | {:.0}s",
        w.clock.day() + 1,
        w.clock.format_hhmm(),
        w.citizens.len(),
        w.households.len(),
        w.economy.treasury,
        w.homeless_people(),
        homeless_hh.len(),
        med,
        free[0], free[1], free[2],
        c(cheapest[0]), c(cheapest[1]), c(cheapest[2]),
        sites[0], sites[1], sites[2],
        debt.len(),
        retirees,
        money.get(money.len() / 2).copied().unwrap_or(0.0),
        money.first().copied().unwrap_or(0.0),
        t0.elapsed().as_secs_f32()
    );
    let _ = Tier::Low;
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let mut w = World::read_save(&args[1]).expect("load");
    let days: u64 = args[2].parse().expect("days");
    let mut minds = HybridMind::new(Box::new(MockBackend::default()));
    let t0 = Instant::now();
    line(&w, &t0);
    let end = w.clock.tick + days * 1440;
    while w.clock.tick < end {
        w.tick(&mut minds);
        w.drain_events();
        if w.clock.tick % 1440 == 0 {
            line(&w, &t0);
        }
    }
    if let Some(out) = args.get(3) {
        std::fs::write(out, w.to_ron().unwrap()).unwrap();
    }
}
