//! [r19-flagsS] Probe for Harvey's sim flags FL13 (taxis and their
//! drivers), FL14b (who lives up the hills), FL15 (homes up steps), FL17
//! (an office's books) and FL21 (lorries going home). Not part of the game.
//!
//! cargo run --profile fast -p nd_sim --example r19_flagss_probe -- <save.ron> [hours]
//!
//! Prints the readings on the save, then (with `hours`) runs that long and
//! prints them again with the population and the treasury.

use nd_minds::{HybridMind, MockBackend};
use nd_sim::vehicle::Errand;
use nd_sim::World;

fn readings(w: &World) {
    // FL17: offices and their story.
    let mut offices = 0;
    for (id, b) in w.buildings.iter() {
        let Some(z) = &b.business() else { continue };
        if z.kind != nd_sim::BusinessKind::Office || z.closed {
            continue;
        }
        offices += 1;
        if b.name == "Namara Data" || offices <= 2 {
            if let Some(s) = w.business_story(id) {
                println!("FL17 {} ({} staff): why {:?} | doing {:?}", b.name, b.workers.len(), s.why, s.doing);
            }
        }
    }
    println!("FL17 offices open: {offices}");
    // FL13: cabs on the road, their label and driver.
    let (mut cabs, mut named, mut contract) = (0, 0, 0);
    for (id, c) in w.traffic.cars.iter() {
        if !matches!(c.errand, Errand::Taxi(_)) {
            continue;
        }
        cabs += 1;
        let j = w.car_journey(id);
        match j.as_ref().map(|j| &j.driver) {
            Some(nd_sim::world::Driver::Citizen(_)) => named += 1,
            _ => contract += 1,
        }
        if cabs <= 3 {
            println!("FL13 {:?}: {:?} | driver {:?} | {:?}", id, w.car_label(id), j.as_ref().map(|j| j.driver.clone()), j.as_ref().map(|j| j.purpose.clone()));
        }
    }
    println!("FL13 cabs on the road {cabs}: driven by a named citizen {named}, by nobody known {contract}");
    for co in w.taxi_companies() {
        let b = &w.buildings[co];
        let drivers: Vec<_> = b.workers.iter().filter_map(|c| w.citizens.get(*c)).filter(|c| c.role == Some(nd_sim::roles::Role::CabDriver)).collect();
        let working = drivers.iter().filter(|c| matches!(c.activity, nd_sim::Activity::Working)).count();
        let inside = drivers.iter().filter(|c| matches!(c.activity, nd_sim::Activity::Working) && c.inside == Some(co)).count();
        println!("FL13 company {}: jobs {} workers {} cab drivers {} working {} inside {} cabs {}", b.name, b.jobs, b.workers.len(), drivers.len(), working, inside, w.taxis.fleet_size(co));
    }
    // FL14b / FL15: homes by how far they climb from the street.
    let mut by: std::collections::BTreeMap<(&str, u8), (u32, u32)> = Default::default();
    let mut path_sites = 0;
    let mut path_homes = 0;
    for (id, b) in w.buildings.iter() {
        if b.land_use != nd_sim::LandUse::Residential {
            continue;
        }
        let Some(l) = w.building_lot(id) else { continue };
        if !l.car_access() {
            path_homes += 1;
            if b.construction.is_some() {
                path_sites += 1;
            }
        }
        if b.construction.is_some() {
            continue;
        }
        let climb = w.home_climb(id);
        let band = if climb < 4.0 { "flat <4m" } else if climb < 10.0 { "4-10m" } else { "steep 10m+" };
        for &h in &b.households {
            let t = w.household_tier(h);
            let e = by.entry((band, t as u8)).or_default();
            e.0 += 1;
            e.1 += w.households.get(h).map_or(0, |x| x.members.len() as u32);
        }
    }
    for ((band, t), (n, p)) in &by {
        println!("FL14b {band:<10} {:<4} households {n:>5} people {p:>6}", ["low", "mid", "high"][*t as usize]);
    }
    println!("FL15 homes on a footpath (no road to the door) {path_homes}, of them sites {path_sites}");
    let mut hs: Vec<f32> = w.lots.values().map(|l| w.ground_height(l.center)).collect();
    hs.sort_by(|a, b| a.total_cmp(b));
    let median = hs.get(hs.len() / 2).copied().unwrap_or(0.0);
    for name in ["Cinder Terrace", "Umbra Block", "Aurora Block"] {
        if let Some((id, b)) = w.buildings.iter().find(|(_, b)| b.name == name) {
            let l = w.building_lot(id);
            let (lo, hi) = l.map_or((0.0, 0.0), |l| l.polygon.iter().map(|p| w.ground_height(*p)).fold((f32::MAX, f32::MIN), |(a, b), h| (a.min(h), b.max(h))));
            println!("FL14b/15 {name}: tier {:?} car_access {:?} climb {:.1} m lv {:.2} households {} ground {:.1} (median {:.1}) lot fall {:.1} m car_point h {:.1}", b.tier, l.map(|l| l.car_access()), w.home_climb(id), l.map_or(0.0, |l| w.land_value.at(l.center)), b.households.len(), l.map_or(0.0, |l| w.ground_height(l.center)), median, hi - lo, l.map_or(0.0, |l| w.ground_height(l.car_point)));
        }
    }
    // FL21: lorries home in their yard (gone) vs in sight.
    let parked_home = w.traffic.cars.values().filter(|c| c.bay && c.cargo.is_some()).count();
    println!("FL21 lorries standing in bays now {parked_home}; truck yards (firm, yard) {:?}; home today {} firms ({} lorries), yesterday {} firms ({} lorries), max {:?}", w.economy.crews.truck_yards.iter().map(|(f, y)| (w.buildings.get(*f).map(|b| b.name.clone()), w.buildings.get(*y).map(|b| b.name.clone()))).collect::<Vec<_>>(), w.economy.crews.home_today.len(), w.economy.crews.home_today.values().map(|n| *n as u32).sum::<u32>(), w.economy.crews.home_yesterday.len(), w.economy.crews.home_yesterday.values().map(|n| *n as u32).sum::<u32>(), w.economy.crews.home_yesterday.iter().max_by_key(|(_, n)| **n).map(|(b, n)| (w.buildings.get(*b).map(|x| x.name.clone()), *n)));
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let mut w = World::read_save(&args[1]).expect("load");
    let hours: u64 = args.get(2).and_then(|s| s.parse().ok()).unwrap_or(0);
    let (pop0, cash0) = (w.citizens.len(), w.economy.treasury);
    println!("day {} {:02}:{:02} people {pop0} treasury {cash0:.0}", w.clock.day() + 1, w.clock.hour(), w.clock.minute_of_day() % 60);
    readings(&w);
    if hours == 0 {
        return;
    }
    let mut minds = HybridMind::new(Box::new(MockBackend::default()));
    let t0 = std::time::Instant::now();
    let end = w.clock.tick + hours * 60;
    while w.clock.tick < end {
        w.tick(&mut minds);
    }
    println!("--- after {hours} h ({:.0} s): day {} {:02}:{:02} people {pop0} -> {}, treasury {cash0:.0} -> {:.0}", t0.elapsed().as_secs_f32(), w.clock.day() + 1, w.clock.hour(), w.clock.minute_of_day() % 60, w.citizens.len(), w.economy.treasury);
    println!("crews yesterday {:?} today {:?}", w.economy.crews.yesterday, w.economy.crews.today);
    readings(&w);
}
