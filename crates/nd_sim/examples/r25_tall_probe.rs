//! [r25-tall] A saved city run some days headless for the redevelopment
//! pressure work: every midnight the people, homes, free homes, homeless,
//! mean rent, treasury, buildings coming down by reason, and the cheap
//! low buildings standing on dear land; with `x y r` the buildings round
//! a point at the start and the end.
//! `cargo run --profile fast -p nd_sim --example r25_tall_probe -- <save.ron> [days] [x y r]`

use nd_minds::RuleBasedMind;
use nd_sim::{LandUse, Tier, World};
use std::collections::BTreeMap;
use std::time::Instant;

fn line(w: &World) -> String {
    let (mut homes, mut free, mut rent_sum, mut rent_n) = (0u32, 0u32, 0.0f64, 0u32);
    let (mut cheap_dear, mut cheap_dear_homes) = (0u32, 0u32);
    let mut down: BTreeMap<String, u32> = BTreeMap::new();
    for b in w.buildings.values() {
        if let Some(d) = &b.demolition {
            *down.entry(format!("{:?}", d.reason)).or_default() += 1;
        }
        if b.land_use != LandUse::Residential || !b.operating() || b.construction.is_some() {
            continue;
        }
        homes += b.homes as u32;
        free += b.free_homes() as u32;
        rent_sum += b.rent as f64 * b.households.len() as f64;
        rent_n += b.households.len() as u32;
        if b.tier == Tier::Low && w.lot_value(b.lot) >= Tier::HIGH_FROM {
            cheap_dear += 1;
            cheap_dear_homes += b.homes as u32;
        }
    }
    let down: Vec<String> = down.into_iter().map(|(k, n)| format!("{k} {n}")).collect();
    // [r25-tall] The buildings under redevelopment pressure and the sales
    // a real year of it would bring.
    let cases: Vec<nd_sim::world::RedevCase> = w.redev_cases().into_iter().map(|(_, c)| c).collect();
    let per_year: f32 = cases.iter().map(|c| c.rate_per_year).sum();
    let s = &w.estate.stats;
    let press = format!(" | under pressure {} (first in line {}, tower shadow {}, non-conforming {}; {:.1} sales a real year = {:.2} a game day) offers {} sold {} fell through {} held {} | densify deals {} closed {} off {}", cases.len(), cases.iter().filter(|c| c.first_in_line).count(), cases.iter().filter(|c| c.tower_shadow).count(), cases.iter().filter(|c| c.non_conforming).count(), per_year, per_year / 4.0, s.redev_offers_total, s.redev_sales_total, s.redev_lapsed_total, s.redev_held_total, s.densify_deals_total, s.densify_deals_closed_total, s.densify_deals_off_total)
        // [r25-dense] density in place, holdouts, air rights
        + &format!(" | split {} joined {} rooftops {} stacked up {} | rebuilds held for homes {} | holdouts {} sold {} | air rights plots {} | split buildings {}", s.splits_total, s.unsplits_total, s.rooftops_total, s.stacks_grown_total, s.held_for_homes_total, s.holdouts_total, s.holdouts_sold_total, s.air_rights_plots_total, w.buildings.values().filter(|b| b.split > 0).count());
    format!(
        "day {}: pop {} homes {homes} free {free} homeless {} mean rent {:.1} treasury {:.0} | low homes on high land {cheap_dear} ({cheap_dear_homes} homes) | coming down: {}",
        w.clock.day(),
        w.citizens.len(),
        w.homeless_people(),
        rent_sum / rent_n.max(1) as f64,
        w.economy.treasury,
        if down.is_empty() { "none".into() } else { down.join(", ") }
    ) + &press
}

fn around(w: &World, x: f32, y: f32, r: f32) {
    let p = nd_sim::Vec2::new(x, y);
    let mut rows: Vec<(f32, String)> = Vec::new();
    for (id, b) in w.buildings.iter() {
        let Some(l) = w.lots.get(b.lot) else { continue };
        let d = l.center.distance(p);
        if d > r {
            continue;
        }
        let state = if b.demolition.is_some() { " DEMOLITION" } else if b.construction.is_some() { " SITE" } else { "" };
        rows.push((d, format!("  {d:5.0} m {:?} '{}' {:?} {:?} {} fl, {} homes {} jobs, rent {:.0}, land {:.2}, lot {:.0} m2, look {:?}, tower {}, notice {:?}{state}{}", id, b.name, b.land_use, b.tier, b.floors, b.homes, b.jobs, b.rent, w.lot_value(b.lot), l.area(), b.look, b.plot.tower.is_some(), b.notice_until, w.redev_note(id).map(|n| format!(" [{n}]")).unwrap_or_default())));
    }
    rows.sort_by(|a, b| a.0.total_cmp(&b.0));
    for (_, s) in rows {
        println!("{s}");
    }
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let days: u64 = args.get(2).and_then(|s| s.parse().ok()).unwrap_or(1);
    let spot: Option<(f32, f32, f32)> = (args.len() >= 6).then(|| (args[3].parse().unwrap(), args[4].parse().unwrap(), args[5].parse().unwrap()));
    let mut w = World::from_save_bytes(&std::fs::read(&args[1]).unwrap()).expect("load");
    let mut m = RuleBasedMind::default();
    println!("load {}", line(&w));
    if std::env::var("ND_WHY").is_ok() {
        for (id, b) in w.buildings.iter() {
            if b.land_use == LandUse::Residential && b.operating() && b.construction.is_none() && b.tier == Tier::Low && w.lot_value(b.lot) >= Tier::HIGH_FROM && w.redev_case(id).is_none() {
                let owner = b.plot.owner.and_then(|o| w.estate.owners.get(o)).map(|o| format!("{:?}", o.kind)).unwrap_or_default();
                println!("  no case: {:?} '{}' {} fl form {:?} owner {:.40} age {} d, look {:?}, price {:.0}, notice {:?} tenant {}", id, b.name, b.floors, b.plot.form, owner, (w.clock.tick - b.built_tick) / 1440, b.look, w.sale_price(id), b.notice_until, b.is_tenant());
            }
        }
    }
    if let Some((x, y, r)) = spot {
        around(&w, x, y, r);
    }
    let end = w.clock.day() + days;
    // Only the ticks are timed (the day's line above is the probe's own).
    let (mut ticks, mut worst, mut spent) = (0u64, 0.0f64, 0.0f64);
    let mut day = w.clock.day();
    let mut gone: BTreeMap<String, u32> = BTreeMap::new();
    // Each demolition once, by reason, as it starts (checked every tick,
    // outside the timing).
    let mut started: BTreeMap<String, u32> = BTreeMap::new();
    let mut down_now: std::collections::BTreeSet<nd_sim::BuildingId> = w.buildings.iter().filter(|(_, b)| b.demolition.is_some()).map(|(id, _)| id).collect();
    let (mut homeless_sum, mut homeless_max, mut days_n) = (0usize, 0usize, 0usize);
    while w.clock.day() < end {
        let t = Instant::now();
        w.tick(&mut m);
        for e in w.events.drain(..) {
            if let nd_sim::SimEvent::BuildingChanged(b) = e {
                if let Some(d) = w.buildings.get(b).and_then(|x| x.demolition.as_ref()).filter(|d| d.progress == 0.0) {
                    *gone.entry(format!("{:?}", d.reason)).or_default() += 1;
                }
            }
        }
        let el = t.elapsed().as_secs_f64() * 1000.0;
        for (id, b) in w.buildings.iter() {
            match &b.demolition {
                Some(d) => {
                    if down_now.insert(id) {
                        *started.entry(format!("{:?}", d.reason)).or_default() += 1;
                    }
                }
                None => {
                    down_now.remove(&id);
                }
            }
        }
        spent += el;
        worst = worst.max(el);
        ticks += 1;
        if w.clock.day() != day {
            day = w.clock.day();
            println!("{}", line(&w));
            let h = w.homeless_people();
            homeless_sum += h;
            homeless_max = homeless_max.max(h);
            days_n += 1;
        }
    }
    let ms = spent / ticks.max(1) as f64;
    // ND_SAVE_END=<file.ron>: the city as it stands at the end, for the game to load.
    if let Ok(out) = std::env::var("ND_SAVE_END") {
        let f = std::fs::File::create(&out).expect("create save");
        w.write_ron_gz(std::io::BufWriter::new(f)).expect("write save");
        println!("saved {out}");
    }
    println!("after {days} days: {ms:.2} ms a tick (worst {worst:.0}); change events on demolitions starting, by reason (rough): {gone:?}");
    println!("demolitions started (each building once): {started:?}; homeless mean {:.1} max {homeless_max} last {}", homeless_sum as f64 / days_n.max(1) as f64, w.homeless_people());
    if let Some((x, y, r)) = spot {
        around(&w, x, y, r);
    }
}
