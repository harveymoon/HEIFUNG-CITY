//! [r22-fix] Harvey's flag 2 of 2026-11-29 (island city, Habitat 19-E
//! 1052:1, a "glass residence tower" of 3 floors on a huge lot, 5 of 6 homes
//! empty). Prints the building and its lot, how big the town's homes are
//! for their lots, who could afford its rent, and runs the city a game day
//! printing homes, vacancy and population.
//!
//! `cargo run -p nd_sim --example r22_tower_lot_probe --profile fast -- <save> [building idx:ver] [hours]`
use nd_minds::{HybridMind, MockBackend};
use nd_sim::buildings::Tier;
use nd_sim::{BuildingId, LandUse, World};
use slotmap::{Key, KeyData};

fn town(w: &World) -> String {
    let homes: u32 = w.buildings.values().filter(|b| b.operating()).map(|b| b.homes as u32).sum();
    let free: u32 = w.buildings.values().filter(|b| b.operating()).map(|b| b.free_homes() as u32).sum();
    let mut by = [(0u32, 0u32); 3];
    for b in w.buildings.values().filter(|b| b.operating() && b.land_use == LandUse::Residential) {
        by[b.tier.index()].0 += b.homes as u32;
        by[b.tier.index()].1 += b.free_homes() as u32;
    }
    format!(
        "pop {} households {} homes {} free {} ({:.1}%) [low {}/{} mid {}/{} high {}/{} free/homes] treasury {:.0} homeless hh {}",
        w.citizens.len(),
        w.households.len(),
        homes,
        free,
        100.0 * free as f32 / homes.max(1) as f32,
        by[0].1,
        by[0].0,
        by[1].1,
        by[1].0,
        by[2].1,
        by[2].0,
        w.economy.treasury,
        w.households.values().filter(|h| h.home.is_none()).count()
    )
}

fn show(w: &World, id: BuildingId) {
    let Some(b) = w.buildings.get(id) else {
        println!("{id:?} gone");
        return;
    };
    let lot = &w.lots[b.lot];
    println!(
        "{} {:?} {:?} tier {:?} floors {} homes {} households {} residents {} rent {:.2} land value {:.2} lot {:.0} m2 ({:.0} x {:.0}) units {} extra lots {} form {:?} built tick {} look {:?} island {:?}",
        b.name,
        id,
        b.land_use,
        b.tier,
        b.floors,
        b.homes,
        b.households.len(),
        b.residents.len(),
        b.rent,
        b.land_value,
        lot.area(),
        lot.width(),
        lot.depth(),
        b.units.len(),
        b.plot.extra_lots.len(),
        b.plot.form,
        b.built_tick,
        w.district_look_for(b.lot, b.land_use),
        w.island_of(id)
    );
    println!("  height cap {} pressure floors {} demand res {:.2}", w.height_cap(b.lot), w.pressure_floors(b.lot), w.economy.demand_for(LandUse::Residential));
    for &h in &b.households {
        println!("  household {:?} income {:.1}", h, w.household_income(h));
    }
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let mut w = World::read_save(&args[1]).expect("load");
    let (i, v) = args.get(2).and_then(|s| s.split_once(':')).map_or((1052u64, 1u64), |(a, b)| (a.parse().unwrap(), b.parse().unwrap()));
    let id: BuildingId = KeyData::from_ffi((v << 32) | i).into();
    let hours: u64 = args.get(3).and_then(|s| s.parse().ok()).unwrap_or(24);
    println!("day {} {}", w.clock.day(), w.clock.format_hhmm());
    show(&w, id);
    let _ = id.is_null();
    // Homes per lot area, by tier: how much of a lot a residential building uses.
    for tier in [Tier::Low, Tier::Mid, Tier::High] {
        let mut v: Vec<(f32, f32, u8)> = w
            .buildings
            .values()
            .filter(|b| b.operating() && b.land_use == LandUse::Residential && b.tier == tier && b.plot.form.is_none())
            .map(|b| {
                let a = w.lots[b.lot].area();
                (a, b.homes as f32 / a * 1000.0, b.floors)
            })
            .collect();
        v.sort_by(|a, b| a.0.total_cmp(&b.0));
        let n = v.len().max(1);
        let q = |k: usize| v.get(k * (n - 1) / 4).copied().unwrap_or_default();
        println!("{tier:?}: {} plain buildings; lot m2 / homes per 1000 m2 / floors at quartiles: {:?} {:?} {:?} {:?} {:?}", v.len(), q(0), q(1), q(2), q(3), q(4));
        let big: Vec<_> = v.iter().filter(|x| x.0 > 1500.0).collect();
        let free_big: u32 = w.buildings.values().filter(|b| b.operating() && b.land_use == LandUse::Residential && b.tier == tier && w.lots[b.lot].area() > 1500.0).map(|b| b.free_homes() as u32).sum();
        println!("   lots over 1500 m2: {} (mean floors {:.1}, {} free homes)", big.len(), big.iter().map(|x| x.2 as f32).sum::<f32>() / big.len().max(1) as f32, free_big);
    }
    // Who could take a home at this rent: households by income.
    if let Some(b) = w.buildings.get(id) {
        let rent = b.rent;
        let incomes: Vec<f32> = w.households.keys().map(|h| w.household_income(h)).collect();
        let ok = incomes.iter().filter(|&&x| rent <= x * 0.35).count();
        let stress = incomes.iter().filter(|&&x| rent <= x * 0.5).count();
        let mut s = incomes.clone();
        s.sort_by(f32::total_cmp);
        let m = s.len().max(1);
        println!(
            "rent {:.2}: households that afford it comfortably {} / under stress {} of {}; income median {:.0} p75 {:.0} p90 {:.0}",
            rent,
            ok,
            stress,
            incomes.len(),
            s[m / 2],
            s[m * 3 / 4],
            s[m * 9 / 10]
        );
        println!("economy: waiting immigrants {} priced out total {} demand by tier {:?}", w.economy.waiting_immigrants, w.economy.priced_out_total, w.economy.housing_demand_by_tier);
    }
    println!("start: {}", town(&w));
    let mut minds = HybridMind::new(Box::new(MockBackend::default()));
    let per_hour = 60u64;
    for h in 0..hours {
        for _ in 0..per_hour {
            w.tick(&mut minds);
        }
        if (h + 1) % 6 == 0 {
            println!("+{}h day {} {}: {}", h + 1, w.clock.day(), w.clock.format_hhmm(), town(&w));
            show(&w, id);
        }
    }
}
