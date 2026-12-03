//! [r25-stories] Probe: new cities made under each city story, as the New
//! Game screen makes them (a fresh world with its highway and $60,000, the
//! city story set, then the preset's city laid out), each run for `days`
//! game days with the rule-based minds. Prints, per story, once at the end:
//! population, treasury, jobs and workers, works (industrial buildings and
//! their jobs; new ones built since day 1), malls, towers and the tallest
//! building, the city story's levies, the mean tick time, and any panic (a
//! sim fault: the run stops there). Not part of the game.
//!
//! `ND_PROBE_SAVE=<dir>` saves each city at the end.
//!
//! `cargo run --profile fast -p nd_procgen --example city_story_probe -- <preset> <seed> <days> <story|none|random|all|pool> ...`

use nd_minds::RuleBasedMind;
use nd_procgen::citygen::{lay_city, CityPreset};
use nd_sim::stories::Story;
use nd_sim::{LandUse, World, WorldConfig};
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::time::Instant;

fn new_city(preset: CityPreset, seed: u64, story: Option<Story>) -> World {
    // As `Sim::fresh_world` and `Sim::generate_city_story` do.
    let mut landscape = preset.landscape(seed);
    landscape.highway = true;
    let mut w = World::new(WorldConfig { landscape, ..WorldConfig::default() });
    w.economy.treasury = 60_000.0;
    w.economy.ledger = Default::default();
    w.drain_events();
    w.set_city_story(story);
    let seed = w.landscape.params.seed;
    let plan = nd_procgen::citygen::generate(preset, seed, &w.landscape);
    lay_city(&mut w, &plan);
    w.drain_events();
    w
}

fn line(w: &World, label: &str, works_at_start: usize, ms: f64, fault: &str) -> String {
    let jobs: u32 = w.buildings.values().map(|b| b.jobs as u32).sum();
    let workers: usize = w.citizens.values().filter(|c| c.work.is_some()).count();
    let adults = w.citizens.values().filter(|c| c.can_work()).count().max(1);
    let idle = w.citizens.values().filter(|c| c.can_work() && c.work.is_none()).count();
    let works: Vec<_> = w.buildings.values().filter(|b| b.land_use == LandUse::Industrial && b.business.as_ref().is_some_and(|z| z.kind.industry().is_some())).collect();
    let works_jobs: u32 = works.iter().map(|b| b.jobs as u32).sum();
    let towers = w.buildings.values().filter(|b| b.plot.tower.is_some()).count();
    let malls = w.buildings.values().filter(|b| b.plot.form.is_some_and(|f| f.is_mall())).count();
    let tallest = w.buildings.values().map(|b| b.floors).max().unwrap_or(0);
    let shops_on_works_land = w.buildings.values().filter(|b| b.land_use != LandUse::Industrial && w.lots.get(b.lot).is_some_and(|l| l.land_use == LandUse::Industrial)).count();
    let (lev, paid) = w.districts.city.as_ref().map_or((0.0, 0.0), |c| (c.books.levied_yesterday(), c.books.spent_yesterday()));
    format!(
        "{label:<20} day {:>3} pop {:>6} treasury {:>10.0} jobs {:>6} workers {:>6} unemployed {:>4.1}% | works {:>3} ({} at day 1) jobs {:>5} | shops on works land {:>3} | malls {:>2} towers {:>2} tallest {:>2} fl | city levies {:>6.0} paid {:>6.0} | untracked {} | tick {ms:>6.2} ms | {fault}",
        w.clock.day(),
        w.citizens.len(),
        w.economy.treasury,
        jobs,
        workers,
        idle as f32 / adults as f32 * 100.0,
        works.len(),
        works_at_start,
        works_jobs,
        shops_on_works_land,
        malls,
        towers,
        tallest,
        lev,
        paid,
        w.economy.bank.untracked_moves,
    )
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let preset = CityPreset::parse(args.get(1).map_or("grid_plaza", String::as_str)).expect("a city preset");
    let seed: u64 = args.get(2).and_then(|s| s.parse().ok()).unwrap_or(preset.default_seed());
    let days: u64 = args.get(3).and_then(|s| s.parse().ok()).unwrap_or(10);
    let mut stories: Vec<(String, Option<Story>)> = Vec::new();
    for a in &args[4.min(args.len())..] {
        match a.as_str() {
            "none" => stories.push(("No story".into(), None)),
            "all" => stories.extend(Story::ALL.iter().map(|s| (s.label().to_string(), Some(*s)))),
            "pool" => stories.extend(Story::random_pool().into_iter().map(|s| (s.label().to_string(), Some(s)))),
            "random" => {
                let s = World::random_story(seed);
                stories.push((format!("Random={}", s.key()), Some(s)));
            }
            k => {
                let s = Story::parse(k).unwrap_or_else(|| panic!("no story {k}"));
                stories.push((s.label().to_string(), Some(s)));
            }
        }
    }
    println!("{} seed {seed}, {days} days", preset.key());
    for (label, story) in stories {
        let t0 = Instant::now();
        let mut w = new_city(preset, seed, story);
        let works0 = w.buildings.values().filter(|b| b.land_use == LandUse::Industrial).count();
        let mut m = RuleBasedMind::default();
        let end = w.clock.day() + days;
        let t = Instant::now();
        let mut ticks = 0u64;
        let mut fault = "no faults".to_string();
        // [r25-empireind] Money on goods bought from outside and sold out,
        // and local deals, summed over the days (each day's last reading).
        let (mut imp, mut exp, mut deals) = (0.0f64, 0.0f64, 0u64);
        let mut day_seen = w.clock.day();
        let mut last = (0.0f32, 0.0f32, 0u32);
        while w.clock.day() < end {
            if let Err(e) = catch_unwind(AssertUnwindSafe(|| w.tick(&mut m))) {
                fault = format!("FAULT on day {}: {}", w.clock.day(), e.downcast_ref::<String>().cloned().or_else(|| e.downcast_ref::<&str>().map(|s| s.to_string())).unwrap_or_default());
                break;
            }
            w.events.clear();
            ticks += 1;
            if w.clock.day() != day_seen {
                imp += last.0 as f64;
                exp += last.1 as f64;
                deals += last.2 as u64;
                day_seen = w.clock.day();
            }
            let mk = &w.economy.market;
            last = (mk.imports_today, mk.exports_today, mk.deals_today);
        }
        let ms = t.elapsed().as_secs_f64() * 1000.0 / ticks.max(1) as f64;
        println!("{} ({:.0} s)", line(&w, &label, works0, ms, &fault), t0.elapsed().as_secs_f32());
        // [r25-empireind] Industry jobs by kind (filled / offered), and the
        // goods trade over the run.
        // (works, jobs, staffed, closed)
        let mut by: std::collections::BTreeMap<&str, (u32, u32, u32, u32)> = Default::default();
        let mut staff: std::collections::HashMap<nd_sim::BuildingId, u32> = Default::default();
        for c in w.citizens.values() {
            if let Some(b) = c.work {
                *staff.entry(b).or_default() += 1;
            }
        }
        for (bid, b) in w.buildings.iter() {
            let Some(z) = b.business.as_ref() else { continue };
            let Some(k) = z.kind.industry() else { continue };
            let e = by.entry(k.label()).or_default();
            e.0 += 1;
            e.1 += b.jobs as u32;
            e.2 += staff.get(&bid).copied().unwrap_or(0);
            e.3 += z.closed as u32;
        }
        let kinds: Vec<String> = by.iter().map(|(k, (n, j, s, c))| format!("{k} {n} works ({c} closed) {s}/{j} jobs")).collect();
        println!("   industry by kind: {}", if kinds.is_empty() { "none".to_string() } else { kinds.join("; ") });
        // [r25-empireind] Closed businesses, all and works by trade.
        let closed_all = w.buildings.values().filter(|b| b.business.as_ref().is_some_and(|z| z.closed)).count();
        let mut closed_by: std::collections::BTreeMap<String, u32> = Default::default();
        for b in w.buildings.values() {
            if let Some(z) = b.business.as_ref().filter(|z| z.closed && z.kind.industry().is_some()) {
                *closed_by.entry(format!("{:?}", z.kind)).or_default() += 1;
            }
        }
        let cl: Vec<String> = closed_by.iter().map(|(k, n)| format!("{k} {n}")).collect();
        println!("   closed businesses {closed_all}; closed works by trade: {}", if cl.is_empty() { "none".to_string() } else { cl.join(", ") });
        let d = days.max(1) as f64;
        println!("   goods: imports ${:.0}/day, exports ${:.0}/day, local deals {:.0}/day", imp / d, exp / d, deals as f64 / d);
        // `ND_PROBE_SAVE=<dir>`: keep the city to look at in the game.
        if let Ok(dir) = std::env::var("ND_PROBE_SAVE") {
            let key = story.map_or("none", |s| s.key());
            let path = format!("{dir}/city_story_{key}_{}_{seed}_d{}.ron", preset.key(), w.clock.day());
            std::fs::write(&path, w.to_ron().expect("ron")).expect("write the save");
            println!("   saved {path}");
        }
    }
}
