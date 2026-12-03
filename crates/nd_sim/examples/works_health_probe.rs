//! [r25-empireind] Probe: the health of a save's works, by kind. For each
//! industry business kind: works, closed, staffed jobs, mean money, mean
//! revenue and spend over its last books, what it makes and needs, how
//! many stand by the water, and the market's cover of the kind. With
//! `-v`, one line per closed works. Not part of the game.
//!
//! `--days N` runs the save N game days first (rule-based minds);
//! `--light` counts only works where a story allows light industry only
//! (an Empire district); `--save <path>` keeps the city afterwards;
//! `--all-industry` first takes the story off every district whose story
//! allows light industry only (the same city with all industry allowed
//! there: a baseline for `--light`, which then counts those districts).
//!
//! `cargo run --profile fast -p nd_sim --example works_health_probe -- <save.ron> [-v] [--days N] [--light] [--save out.ron]`

use nd_sim::{LandUse, World};
use std::collections::BTreeMap;

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let path = args.get(1).expect("a save");
    let verbose = args.iter().any(|a| a == "-v");
    let light = args.iter().any(|a| a == "--light");
    let opt = |k: &str| args.iter().position(|a| a == k).and_then(|i| args.get(i + 1)).cloned();
    let days: u64 = opt("--days").and_then(|d| d.parse().ok()).unwrap_or(0);
    let mut w = World::from_save_bytes(&std::fs::read(path).expect("read the save")).expect("a save");
    let mut was_light: Vec<u16> = Vec::new();
    if args.iter().any(|a| a == "--all-industry") {
        for d in w.districts.list.iter_mut() {
            if d.story.is_some_and(|s| s.def().factors.industry != nd_sim::story_defs::IndustryPolicy::All) {
                d.story = None;
                was_light.push(d.id);
            }
        }
    }
    let converted0 = w.estate.stats.works_converted_total;
    let mut m = nd_minds::RuleBasedMind::default();
    for _ in 0..days * 1440 {
        w.tick(&mut m);
        w.events.clear();
    }
    if let Some(out) = opt("--save") {
        std::fs::write(&out, w.to_ron().expect("ron")).expect("write");
    }
    let w = w;
    let mut staff: BTreeMap<nd_sim::BuildingId, u32> = BTreeMap::new();
    for c in w.citizens.values() {
        if let Some(b) = c.work {
            *staff.entry(b).or_default() += 1;
        }
    }
    #[derive(Default)]
    struct Row {
        n: u32,
        closed: u32,
        jobs: u32,
        staffed: u32,
        money: f64,
        rev: f64,
        spend: f64,
        books: u32,
        shore: u32,
        empty_input: u32,
    }
    let mut rows: BTreeMap<String, Row> = BTreeMap::new();
    let closed_all = w.buildings.values().filter(|b| b.business.as_ref().is_some_and(|z| z.closed)).count();
    for (bid, b) in w.buildings.iter() {
        let Some(z) = b.business.as_ref() else { continue };
        if z.kind.industry().is_none() || b.land_use != LandUse::Industrial {
            continue;
        }
        let in_light = w.industry_policy(b.lot) != nd_sim::story_defs::IndustryPolicy::All || w.districts.at(w.lots[b.lot].center).is_some_and(|d| was_light.contains(&d.id));
        if light && !in_light {
            continue;
        }
        let r = rows.entry(format!("{:?}", z.kind)).or_default();
        r.n += 1;
        r.closed += z.closed as u32;
        r.jobs += b.jobs as u32;
        r.staffed += staff.get(&bid).copied().unwrap_or(0);
        r.money += z.money as f64;
        for d in &z.books {
            r.rev += d.revenue as f64;
            r.spend += d.spend as f64;
            r.books += 1;
        }
        let shore = w.lots.get(b.lot).is_some_and(|l| l.shore.frontage > 0.0);
        r.shore += shore as u32;
        let recipe = z.kind.recipe();
        let starved = recipe.inputs.iter().any(|(res, _)| z.stock_of(*res) < 0.01);
        r.empty_input += starved as u32;
        if verbose && z.closed {
            let ins: Vec<String> = recipe.inputs.iter().map(|(res, _)| format!("{res:?}={:.1}", z.stock_of(*res))).collect();
            let outs: Vec<String> = recipe.outputs.iter().map(|(res, _)| format!("{res:?}={:.1}", z.stock_of(*res))).collect();
            println!("  closed {:?} {:?} jobs {} money {:.0} days_open {} shore {} in [{}] out [{}] books {:?}", bid, z.kind, b.jobs, z.money, z.days_open, shore, ins.join(" "), outs.join(" "), z.books.iter().map(|d| (d.revenue as i32, d.spend as i32)).collect::<Vec<_>>());
        }
    }
    let shells = w.buildings.iter().filter(|(id, b)| b.land_use == LandUse::Industrial && b.business.is_none() && !b.is_city_structure() && w.works_barred(*id)).count();
    println!("{path}: day {} (+{days}) pop {} closed businesses (all) {closed_all}; works converted to shops in the run {}; empty barred works shells {shells}{}", w.clock.day(), w.citizens.len(), w.estate.stats.works_converted_total - converted0, if light { " [light-only district works]" } else { "" });
    println!("{:<18} {:>5} {:>6} {:>11} {:>9} {:>9} {:>9} {:>5} {:>7} {:>6}  makes <- needs", "kind", "works", "closed", "staff/jobs", "money", "rev/day", "spend/d", "shore", "starved", "cover");
    for (k, r) in &rows {
        let kind = nd_sim::BusinessKind::ALL.iter().find(|x| format!("{x:?}") == *k).copied().expect("kind");
        let recipe = kind.recipe();
        let books = r.books.max(1) as f64;
        let cover = w.economy.cover_of(kind).map_or("-".to_string(), |c| format!("{c:.2}"));
        println!(
            "{k:<18} {:>5} {:>6} {:>5}/{:<5} {:>9.0} {:>9.0} {:>9.0} {:>5} {:>7} {:>6}  {:?} <- {:?}",
            r.n,
            r.closed,
            r.staffed,
            r.jobs,
            r.money / r.n as f64,
            r.rev / books,
            r.spend / books,
            r.shore,
            r.empty_input,
            cover,
            recipe.outputs.iter().map(|o| o.0).collect::<Vec<_>>(),
            recipe.inputs.iter().map(|o| o.0).collect::<Vec<_>>()
        );
    }
}
