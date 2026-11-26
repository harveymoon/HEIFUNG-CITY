//! [r18-jobs] Probe: load a save and run `DAYS` whole days (3 by default),
//! printing at each midnight: population, treasury, unemployment, the
//! day's home-to-work commutes (minutes from leaving home to stepping into
//! work: mean, median, p90) and the straight-line home-to-work distance of
//! everyone in a job, jobs and workers by land use, and the shops, works
//! and bars shut for a rebuild (a building or demolition site where a
//! business stood or will reopen). `SAVE=path` writes the world at the end.
//!
//! cargo run --profile fast -p nd_sim --example job_growth_probe -- save.ron

use nd_sim::citizens::CitizenId;
use nd_sim::{LandUse, World};
use std::collections::HashMap;

fn line(w: &World, commutes: &mut Vec<f32>, trips: &mut Vec<f32>) {
    let mut t = std::mem::take(trips);
    t.sort_by(|a, b| a.total_cmp(b));
    let tn = t.len().max(1) as f32;
    let mut s = std::mem::take(commutes);
    s.sort_by(|a, b| a.total_cmp(b));
    let n = s.len().max(1) as f32;
    let dists: Vec<f32> = w
        .citizens
        .values()
        .filter_map(|c| {
            let h = w.buildings.get(c.home?)?;
            let j = w.buildings.get(c.work?)?;
            Some(w.lots.get(h.lot)?.center.distance(w.lots.get(j.lot)?.center))
        })
        .collect();
    let dn = dists.len().max(1) as f32;
    let mut ds = dists.clone();
    ds.sort_by(|a, b| a.total_cmp(b));
    println!(
        "day {:3} pop {:6} treasury {:>12.0} unemployed {:5}/{:5} ({:.1}%) jobs {} free {} | home-to-work {} mean {:.1} median {:.0} p90 {:.0} min | trips to work {} mean {:.1} median {:.0} p90 {:.0} min | home-work dist mean {:.0} m median {:.0} p90 {:.0}",
        w.clock.day(),
        w.citizens.len(),
        w.economy.treasury,
        w.economy.unemployed,
        w.economy.working_age,
        w.economy.unemployment_share() * 100.0,
        w.economy.jobs_total,
        w.economy.jobs_free,
        s.len(),
        s.iter().sum::<f32>() / n,
        s.get(s.len() / 2).copied().unwrap_or(0.0),
        s.get(s.len() * 9 / 10).copied().unwrap_or(0.0),
        t.len(),
        t.iter().sum::<f32>() / tn,
        t.get(t.len() / 2).copied().unwrap_or(0.0),
        t.get(t.len() * 9 / 10).copied().unwrap_or(0.0),
        dists.iter().sum::<f32>() / dn,
        ds.get(ds.len() / 2).copied().unwrap_or(0.0),
        ds.get(ds.len() * 9 / 10).copied().unwrap_or(0.0),
    );
    let mut parts = Vec::new();
    for lu in [LandUse::Commercial, LandUse::Industrial, LandUse::Entertainment, LandUse::Civic, LandUse::Residential, LandUse::Park] {
        let bs: Vec<_> = w.buildings.values().filter(|b| b.land_use == lu && b.construction.is_none()).collect();
        let jobs: u32 = bs.iter().map(|b| b.jobs as u32).sum();
        let workers: usize = bs.iter().map(|b| b.workers.len()).sum();
        parts.push(format!("{lu:?} {jobs}/{workers}"));
    }
    let shut: Vec<_> = w
        .buildings
        .values()
        .filter(|b| matches!(b.land_use, LandUse::Commercial | LandUse::Industrial | LandUse::Entertainment) && (b.construction.is_some() || b.demolition.is_some()) && b.business.is_some())
        .collect();
    let site_jobs: u32 = w.buildings.values().filter(|b| b.construction.is_some()).map(|b| b.jobs as u32).sum();
    println!(
        "        jobs/workers by use (open buildings): {} | businesses shut for a rebuild {} | site crews {} | buyouts {} merges {} | gig/homeless {}",
        parts.join(", "),
        shut.len(),
        site_jobs,
        w.estate.stats.buyouts_total,
        w.estate.stats.merges_total,
        w.homeless_people(),
    );
}

fn main() {
    let src = std::env::args().nth(1).expect("save path");
    let mut w = World::read_save(&src).expect("load");
    let mut minds = nd_minds::RuleBasedMind::default();
    let days: u64 = std::env::var("DAYS").ok().and_then(|s| s.parse().ok()).unwrap_or(3);
    println!("loaded {src}: day {} {:02}:{:02}, {} people", w.clock.day(), w.clock.hour(), w.clock.minute_of_day() % 60, w.citizens.len());
    let mut commutes: Vec<f32> = Vec::new();
    let mut trips: Vec<f32> = Vec::new();
    line(&w, &mut commutes, &mut trips);
    let mut to_work: HashMap<CitizenId, u64> = HashMap::new();
    // Trips to work by the mode they began on, and by straight-line distance.
    let mut by_mode: std::collections::BTreeMap<String, (u32, f32, f32)> = Default::default();
    let mut by_dist: std::collections::BTreeMap<u32, (u32, f32)> = Default::default();
    let mut started: HashMap<CitizenId, (String, f32)> = HashMap::new();
    let end = (w.clock.tick / 1440 + 1 + days) * 1440 + 1;
    let mut inside: HashMap<CitizenId, Option<nd_sim::buildings::BuildingId>> = w.citizens.iter().map(|(id, c)| (id, c.inside)).collect();
    let mut left_home: HashMap<CitizenId, u64> = HashMap::new();
    let t0 = std::time::Instant::now();
    while w.clock.tick < end {
        w.tick(&mut minds);
        w.drain_events();
        let tick = w.clock.tick;
        for (id, c) in w.citizens.iter() {
            // The trip to work itself: from setting off for it (by any
            // mode) to stepping in; dropped if they go in anywhere else.
            if matches!(c.activity, nd_sim::Activity::Traveling { purpose: nd_sim::citizens::Purpose::Work, .. }) {
                to_work.entry(id).or_insert(tick);
                if !started.contains_key(&id) {
                    let d = match (c.home.and_then(|h| w.buildings.get(h)), c.work.and_then(|j| w.buildings.get(j))) {
                        (Some(h), Some(j)) => w.lots.get(h.lot).zip(w.lots.get(j.lot)).map_or(0.0, |(a, b)| a.center.distance(b.center)),
                        _ => 0.0,
                    };
                    started.insert(id, (String::new(), d));
                }
            }
            let before = inside.get(&id).copied().flatten();
            if before == c.inside {
                continue;
            }
            if before.is_some() && before == c.home && c.inside.is_none() {
                left_home.insert(id, tick);
            }
            if c.inside.is_some() && c.inside == c.work {
                if let Some(t0) = left_home.remove(&id) {
                    commutes.push((tick - t0) as f32);
                }
                if let Some(t0) = to_work.remove(&id) {
                    let m = (tick - t0) as f32;
                    trips.push(m);
                    if let Some((_, d)) = started.remove(&id) {
                        let mode = format!("{:?}", c.commute.last_mode.or(c.commute.mode));
                        let e = by_mode.entry(mode).or_default();
                        e.0 += 1;
                        e.1 += m;
                        e.2 += d;
                        let e = by_dist.entry((d / 250.0) as u32).or_default();
                        e.0 += 1;
                        e.1 += m;
                    }
                }
            } else if c.inside.is_some() {
                to_work.remove(&id);
                started.remove(&id);
            }
            inside.insert(id, c.inside);
        }
        if tick % 1440 == 0 {
            line(&w, &mut commutes, &mut trips);
            eprintln!("  ({:.0} s so far)", t0.elapsed().as_secs_f32());
        }
    }
    // [r18-jobs] The buildings grown in place (`LIST=1`).
    println!("job growth: {:?}", w.job_growth);
    for (m, (n, t, d)) in &by_mode {
        println!("trips to work by mode {m:10} {n:6} mean {:.1} min, straight line {:.0} m", t / *n as f32, d / *n as f32);
    }
    for (k, (n, t)) in &by_dist {
        println!("trips to work {:4}-{:4} m: {n:6} mean {:.1} min", k * 250, k * 250 + 250, t / *n as f32);
    }
    if std::env::var_os("LIST").is_some() {
        for (id, b) in w.buildings.iter() {
            let Some(x) = b.extension else { continue };
            let pos = w.lots.get(b.lot).map(|l| l.center).unwrap_or_default();
            println!(
                "extension {:?} {:?} {:?} '{}' floors {} jobs {} workers {} active {} done {} at ({:.0}, {:.0}) units {} form {:?} tier {:?} lots {} tenant_of {:?} recomputed {} special {} parking {} site {} demolition {:?}",
                id,
                b.land_use,
                b.business.as_ref().map(|z| z.kind),
                b.name,
                b.floors,
                b.jobs,
                b.workers.len(),
                x.active,
                x.done_total,
                pos.x,
                pos.y,
                b.units.len(),
                b.plot.form,
                b.tier,
                1 + b.plot.extra_lots.len(),
                b.unit_of,
                {
                    let mut g = b.clone();
                    g.recompute_capacity();
                    g.jobs
                },
                b.is_special(),
                b.is_parking(),
                b.construction.is_some(),
                b.demolition.as_ref().map(|d| d.reason)
            );
        }
    }
    if let Ok(path) = std::env::var("SAVE") {
        let f = std::fs::File::create(&path).expect("save file");
        w.write_ron_gz(std::io::BufWriter::new(f)).expect("save written");
        println!("saved {path}");
    }
}
