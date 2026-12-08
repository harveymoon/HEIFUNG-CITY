//! [r18-hunger] Probe: the food map of a save by district, at load and
//! after each day run (at 18:00): residents, the hungry, food sellers and
//! their staff, groceries on the shelves, and how far the homes are from
//! the nearest grocer (and from one with groceries on the shelf right now).
//!
//! cargo run --profile fast -p nd_sim --example food_map -- saves/city.ron 1

use nd_sim::market::Resource;
use nd_sim::{BusinessKind, World};
use std::collections::BTreeMap;

#[derive(Default)]
struct Row {
    homes: u32,
    residents: u32,
    hungry: u32,
    starving: u32,
    grocers: u32,
    stocked: u32,
    jobs: u32,
    staff: u32,
    stock: f32,
    meals: u32,
    d_any: f32,
    d_stocked: f32,
    far: u32,
}

fn table(w: &World) {
    let mut grocers: Vec<(glam::Vec2, bool)> = Vec::new();
    let mut rows: BTreeMap<String, Row> = BTreeMap::new();
    let district = |p: glam::Vec2| w.districts.at(p).map(|d| d.name.clone()).unwrap_or_else(|| "(none)".into());
    for b in w.buildings.values() {
        let Some(z) = &b.business() else { continue };
        if z.closed || !b.operating() || b.construction.is_some() {
            continue;
        }
        let Some(l) = w.lots.get(b.lot) else { continue };
        let r = rows.entry(district(l.center)).or_default();
        if z.kind == BusinessKind::Grocery {
            let s = z.stock_of(Resource::Groceries);
            grocers.push((l.center, s >= 1.0));
            r.grocers += 1;
            r.stocked += (s >= 1.0) as u32;
            r.jobs += b.jobs as u32;
            r.staff += b.workers.len() as u32;
            r.stock += s;
        } else if z.kind.cooks_meals() || matches!(z.kind, BusinessKind::Bakery | BusinessKind::Cafe) {
            r.meals += 1;
        }
    }
    for b in w.buildings.values() {
        if b.residents.is_empty() {
            continue;
        }
        let Some(l) = w.lots.get(b.lot) else { continue };
        let p = l.center;
        let r = rows.entry(district(p)).or_default();
        let n = b.residents.len() as u32;
        r.homes += 1;
        r.residents += n;
        for c in b.residents.iter().filter_map(|c| w.citizens.get(*c)) {
            r.hungry += (c.satiety < 0.3) as u32;
            r.starving += (c.hungry_days >= 2) as u32;
        }
        let d = grocers.iter().map(|(g, _)| g.distance(p)).fold(f32::INFINITY, f32::min);
        let ds = grocers.iter().filter(|(_, s)| *s).map(|(g, _)| g.distance(p)).fold(f32::INFINITY, f32::min);
        r.d_any += d.min(5000.0) * n as f32;
        r.d_stocked += ds.min(5000.0) * n as f32;
        r.far += if d > 800.0 { n } else { 0 };
    }
    let mut v: Vec<_> = rows.into_iter().collect();
    v.sort_by(|a, b| b.1.residents.cmp(&a.1.residents));
    println!("  {:<18} {:>6} {:>6} {:>5} {:>5} | {:>3} {:>3} {:>5} {:>5} {:>6} {:>4} | {:>6} {:>6} {:>6}", "district", "people", "hungry", "%", "starv", "gro", "stk", "jobs", "staff", "stock", "eat", "d_gro", "d_stk", ">800m");
    for (k, r) in v.iter().filter(|(_, r)| r.residents > 0 || r.grocers > 0) {
        let n = r.residents.max(1) as f32;
        println!(
            "  {:<18} {:>6} {:>6} {:>4.0}% {:>5} | {:>3} {:>3} {:>5} {:>5} {:>6.0} {:>4} | {:>6.0} {:>6.0} {:>6}",
            k.chars().take(18).collect::<String>(),
            r.residents,
            r.hungry,
            r.hungry as f32 / n * 100.0,
            r.starving,
            r.grocers,
            r.stocked,
            r.jobs,
            r.staff,
            r.stock,
            r.meals,
            r.d_any / n,
            r.d_stocked / n,
            r.far
        );
    }
    let people: u32 = v.iter().map(|(_, r)| r.residents).sum();
    let jobs: u32 = v.iter().map(|(_, r)| r.jobs).sum();
    let staff: u32 = v.iter().map(|(_, r)| r.staff).sum();
    println!("  town: {people} housed, grocers {} jobs {jobs} staff {staff} ({:.1} grocery jobs per 100 people)", grocers.len(), jobs as f32 / people.max(1) as f32 * 100.0);
}

/// What the shops in each district are (KINDS=1): kind, how many, jobs,
/// tenants of a bigger building, and residents in mega-blocks.
fn kinds(w: &World) {
    let district = |p: glam::Vec2| w.districts.at(p).map(|d| d.name.clone()).unwrap_or_else(|| "(none)".into());
    let mut m: BTreeMap<String, BTreeMap<String, (u32, u32, u32, u32)>> = BTreeMap::new();
    for b in w.buildings.values() {
        let Some(z) = &b.business() else { continue };
        if b.land_use != nd_sim::LandUse::Commercial || b.construction.is_some() {
            continue;
        }
        let Some(l) = w.lots.get(b.lot) else { continue };
        let e = m.entry(district(l.center)).or_default().entry(z.kind.label().to_string()).or_default();
        e.0 += 1;
        e.1 += b.jobs as u32;
        e.2 += b.is_tenant() as u32;
        e.3 += z.closed as u32;
    }
    for (d, k) in m {
        let mut v: Vec<_> = k.into_iter().collect();
        v.sort_by(|a, b| b.1 .1.cmp(&a.1 .1));
        let s: Vec<String> = v.iter().take(14).map(|(k, (n, j, t, c))| format!("{k} {n}/{j}j{}{}", if *t > 0 { format!("/{t}t") } else { String::new() }, if *c > 0 { format!("/{c}shut") } else { String::new() })).collect();
        println!("  {d}: {}", s.join(", "));
    }
    let mut mb: BTreeMap<String, (u32, u32)> = BTreeMap::new();
    for b in w.buildings.values() {
        if b.residents.is_empty() {
            continue;
        }
        let Some(l) = w.lots.get(b.lot) else { continue };
        let e = mb.entry(district(l.center)).or_default();
        let big = b.plot.form.is_some_and(|f| f.is_mall()) || b.homes >= 200;
        if big {
            e.0 += b.residents.len() as u32;
        }
        e.1 += b.residents.len() as u32;
    }
    for (d, (big, all)) in mb {
        println!("  {d}: {big} of {all} residents in buildings of 200+ homes");
    }
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let src = args.get(1).cloned().expect("save path");
    let days: u32 = args.get(2).and_then(|s| s.parse().ok()).unwrap_or(1);
    let mut w = World::read_save(&src).expect("load");
    let mut minds = nd_minds::RuleBasedMind::default();
    println!("load: day {} {:02}:00", w.clock.day(), w.clock.hour());
    table(&w);
    if std::env::var("KINDS").is_ok() {
        kinds(&w);
    }
    for _ in 0..days {
        loop {
            w.tick(&mut minds);
            w.drain_events();
            if w.clock.minute_of_day() == 18 * 60 {
                break;
            }
        }
        println!("day {} 18:00", w.clock.day());
        table(&w);
        loop {
            w.tick(&mut minds);
            w.drain_events();
            if w.clock.minute_of_day() == 0 {
                break;
            }
        }
    }
}
