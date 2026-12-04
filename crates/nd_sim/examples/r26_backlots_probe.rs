//! [r26-backlots] Backland over a month: the empty landlocked plots of a
//! saved city now and after `days` game days (count, hectares), and what
//! took the ones that went (a neighbour's back use, a building of its own,
//! a site merged over it); homes, jobs, people, treasury and tick time a
//! day. Written against the API main had too, so the same file measures
//! before and after. Not part of the game.
//!
//! `cargo run --profile fast -p nd_sim --example r26_backlots_probe -- <save.ron> [days]`
//! `ND_SAVE_OUT=<file>` writes the city at the end (for pictures).
use nd_sim::LandUse;
use std::collections::BTreeMap;

fn empty_back(w: &nd_sim::World) -> Vec<(nd_sim::LotId, f32)> {
    w.lots
        .iter()
        .filter(|(id, l)| l.landlocked && l.building.is_none() && w.back_lot_use(*id).is_none() && l.park.is_none() && l.land_use != LandUse::Park && !l.shore.beach)
        .map(|(id, l)| (id, l.area()))
        .collect()
}

fn line(w: &nd_sim::World) -> String {
    let homes: u32 = w.buildings.values().map(|b| b.homes as u32).sum();
    let jobs: u32 = w.buildings.values().map(|b| b.jobs as u32).sum();
    let e = empty_back(w);
    let ha: f32 = e.iter().map(|x| x.1).sum::<f32>() / 10_000.0;
    let let_: usize = w.buildings.values().map(|b| b.households.len()).sum();
    let div: f64 = w.economy.bank.yesterday().map_or(0.0, |d| d.cells.iter().filter(|c| c.kind == nd_sim::bank::Kind::Dividend).map(|c| c.dollars()).sum());
    format!(
        "day {} pop {} homes {homes} (empty {}) dividends {div:.0} jobs {jobs} unemployed {:.1}% closures {} treasury {:.0} empty landlocked {} ({ha:.1} ha)",
        w.clock.day() + 1,
        w.citizens.len(),
        (homes as usize).saturating_sub(let_),
        w.economy.unemployment_share() * 100.0,
        w.economy.market.closed_total,
        w.economy.treasury,
        e.len()
    )
}

/// Farms (fields, pastures, pens): count, plots in all, the most plots on
/// one, and how many span 4 plots or more.
fn farm_ids(w: &nd_sim::World) -> Vec<(nd_sim::BuildingId, nd_sim::LotId)> {
    use nd_sim::BusinessKind as K;
    w.buildings
        .iter()
        .filter(|(_, b)| b.business.as_ref().is_some_and(|z| !z.closed && matches!(z.kind, K::GrainFarm | K::Dairy | K::CowFarm | K::ChickenFarm | K::Feedlot)))
        .map(|(id, b)| (id, b.lot))
        .collect()
}

fn farms(w: &nd_sim::World) -> String {
    use nd_sim::BusinessKind as K;
    let v: Vec<usize> = w
        .buildings
        .values()
        .filter(|b| b.business.as_ref().is_some_and(|z| matches!(z.kind, K::GrainFarm | K::Dairy | K::CowFarm | K::ChickenFarm | K::Feedlot)))
        .map(|b| b.plot.lots(b.lot).len())
        .collect();
    let ha: f32 = w
        .buildings
        .values()
        .filter(|b| b.business.as_ref().is_some_and(|z| matches!(z.kind, K::GrainFarm | K::Dairy | K::CowFarm | K::ChickenFarm | K::Feedlot)))
        .flat_map(|b| b.plot.lots(b.lot))
        .filter_map(|l| w.lots.get(l))
        .map(|l| l.area())
        .sum::<f32>()
        / 10_000.0;
    format!("farms {} on {} plots ({ha:.1} ha), most {}, with 4+ plots {}", v.len(), v.iter().sum::<usize>(), v.iter().max().copied().unwrap_or(0), v.iter().filter(|n| **n >= 4).count())
}

/// Built lots (id, outline) hashed: the same on main and the branch when
/// no built lot moved on load.
fn built_lots_hash(w: &nd_sim::World) -> (usize, u64) {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    let mut n = 0;
    for (id, l) in w.lots.iter() {
        if l.building.is_none() {
            continue;
        }
        n += 1;
        format!("{id:?}").hash(&mut h);
        format!("{:?}", l.land_use).hash(&mut h);
        for p in &l.polygon {
            p.x.to_bits().hash(&mut h);
            p.y.to_bits().hash(&mut h);
        }
    }
    (n, h.finish())
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let mut w = nd_sim::World::read_save(&args[1]).expect("load");
    let days: u64 = args.get(2).and_then(|s| s.parse().ok()).unwrap_or(0);
    let mut minds = nd_minds::RuleBasedMind::default();
    println!("start {}", line(&w));
    let (nb, hb) = built_lots_hash(&w);
    let all: Vec<_> = w.lots.iter().map(|(id, l)| (id, l.polygon.clone())).collect();
    println!("  load: lots {} built {nb} built-lot hash {hb:016x} parcels {} under a deck {} | {}", all.len(), w.parcels.parcels.len(), w.parcels.parcels.iter().filter(|p| p.under_deck).count(), farms(&w));
    // BRANCH-ONLY {
    // why the free backland is still empty (its readiest
    // neighbour's reason; digits dropped so like reasons count together).
    let mut why: BTreeMap<String, u32> = BTreeMap::new();
    for (id, _) in w.lots.iter().filter(|(id, _)| w.back_lot_free(*id)) {
        let ns = w.back_lot_neighbours(id);
        let k = match ns.first() {
            None => {
                // Who touches it and takes none (or nobody touches it).
                let l = &w.lots[id];
                let mut kinds: Vec<String> = w
                    .lots
                    .iter()
                    .filter(|(_, m)| m.building.is_some() && m.center.distance(l.center) < 170.0 && nd_sim::estate::lots_touch(l, m))
                    .filter_map(|(_, m)| w.buildings.get(m.building?))
                    .map(|b| {
                        if b.plot.tower.is_some() {
                            "tower".to_string()
                        } else if b.plot.megablock.is_some() {
                            "megablock".to_string()
                        } else if b.is_special() || b.is_city_structure() {
                            "special/city".to_string()
                        } else if b.is_tenant() {
                            "tenant".to_string()
                        } else if b.is_parking() {
                            "parking".to_string()
                        } else if let Some(z) = &b.business {
                            if nd_sim::estate::grows_in_place(z.kind) { format!("grows in place ({})", z.kind.label()) } else { format!("works on {:?} zone", l.land_use) }
                        } else {
                            format!("homes={} lu={:?}", b.homes, b.land_use)
                        }
                    })
                    .collect();
                kinds.sort();
                kinds.dedup();
                if kinds.is_empty() { "nobody touches it".to_string() } else { format!("no use: {}", kinds.join(", ")) }
            }
            Some(n) => match &n.why_not {
                None => format!("ready: {}", n.use_.label()),
                Some(r) => format!("{}: {}", n.use_.label(), r.chars().filter(|c| !c.is_ascii_digit()).collect::<String>()),
            },
        };
        *why.entry(k).or_default() += 1;
    }
    let mut wv: Vec<_> = why.into_iter().collect();
    wv.sort_by(|a, b| b.1.cmp(&a.1));
    for (k, n) in wv {
        println!("  free backland: {n:4} {k}");
    }
    // } BRANCH-ONLY
    let mut max_tick = 0.0f64;
    let before = empty_back(&w);
    let start = w.clock.day();
    let mut total_ticks = 0u64;
    let mut total_secs = 0.0f64;
    let farms0 = farm_ids(&w);
    let mut gone: BTreeMap<String, u32> = BTreeMap::new();
    while w.clock.day() < start + days {
        let d = w.clock.day();
        // BRANCH-ONLY {
        let held: Vec<(nd_sim::LotId, nd_sim::BuildingId, String)> = w.estate.backlots.iter().map(|(l, r)| (*l, r.by, r.use_.label().to_string())).collect();
        // } BRANCH-ONLY
        let t = std::time::Instant::now();
        let mut n = 0u64;
        let mut day_max = 0.0f64;
        while w.clock.day() == d {
            let t1 = std::time::Instant::now();
            w.tick(&mut minds);
            day_max = day_max.max(t1.elapsed().as_secs_f64() * 1000.0);
            n += 1;
        }
        // BRANCH-ONLY {
        // Back plots let go today, by what became of their holder.
        for (lid, by, use_) in &held {
            if w.estate.backlots.get(lid).is_some_and(|r| r.by == *by) {
                continue;
            }
            let why = if let Some(r) = w.estate.backlots.get(lid) {
                format!("sold on ({})", r.use_.label())
            } else {
                match w.buildings.get(*by) {
                    None => "holder demolished".to_string(),
                    Some(b) if b.is_derelict() => "holder run down".to_string(),
                    Some(b) if b.business.as_ref().is_some_and(|z| z.closed) => format!("holder closed ({})", b.business.as_ref().unwrap().kind.label()),
                    Some(b) if b.business.is_none() && b.homes == 0 => "holder empty".to_string(),
                    Some(_) if w.lots.get(*lid).is_some_and(|l| l.building.is_some()) => "plot built over".to_string(),
                    Some(b) if b.demolition.is_some() => "holder coming down".to_string(),
                    _ => "plot gone or changed".to_string(),
                }
            };
            *gone.entry(format!("{why}: {use_}")).or_default() += 1;
        }
        // } BRANCH-ONLY
        let s = t.elapsed().as_secs_f64();
        total_ticks += n;
        total_secs += s;
        max_tick = max_tick.max(day_max);
        let night = 0.0f64;
        // BRANCH-ONLY {
        let night = night + nd_sim::World::back_lots_night_ms();
        // } BRANCH-ONLY
        println!("{} | {:.2} ms/tick, slowest tick {day_max:.0} ms, back-lot nights so far {night:.0} ms", line(&w), s * 1000.0 / n.max(1) as f64);
    }
    if days == 0 {
        return;
    }
    // What took the plots that were empty at the start.
    let mut by: BTreeMap<String, (u32, f32)> = BTreeMap::new();
    for (lid, area) in &before {
        let what = match w.lots.get(*lid) {
            None => "plot gone (rezoned or cut by a road)".to_string(),
            Some(l) => {
                if let Some(r) = w.back_lot_use(*lid) {
                    let b = &w.buildings[r.by];
                    format!("back {} ({})", r.use_.label(), b.business.as_ref().map_or("homes", |z| z.kind.label()))
                } else if let Some(b) = l.building.and_then(|b| w.buildings.get(b)) {
                    let merged = b.lot != *lid;
                    let kind = b.business.as_ref().map_or(if b.homes > 0 { "homes" } else { "other" }, |z| z.kind.label());
                    if merged {
                        format!("site of a {kind}")
                    } else {
                        format!("built on: {kind}")
                    }
                } else if !l.landlocked {
                    "no longer landlocked".to_string()
                } else {
                    continue;
                }
            }
        };
        let e = by.entry(what).or_default();
        e.0 += 1;
        e.1 += area / 10_000.0;
    }
    println!("end {} | mean {:.2} ms/tick over {days} days, slowest {max_tick:.0} ms", line(&w), total_secs * 1000.0 / total_ticks.max(1) as f64);
    println!("  end: {} | parcels under a deck {}", farms(&w), w.parcels.parcels.iter().filter(|p| p.under_deck).count());
    // Built lots of the start that moved (outline changed) by the end.
    let moved = all.iter().filter(|(id, p)| w.lots.get(*id).is_some_and(|l| l.building.is_some() && l.polygon != *p)).count();
    println!("  built lots whose outline changed over the run: {moved}");
    let mut v: Vec<_> = by.into_iter().collect();
    v.sort_by(|a, b| b.1 .0.cmp(&a.1 .0));
    for (k, (n, ha)) in v {
        println!("  taken: {n:4} ({ha:.2} ha) {k}");
    }
    println!("  back plots now: {}", w.backland_summary());
    let mut gv: Vec<_> = gone.into_iter().collect();
    gv.sort_by(|a, b| b.1.cmp(&a.1));
    for (k, n) in gv {
        println!("  let go: {n:4} {k}");
    }
    // Farms of the start that are no longer farming: bought into another
    // farm's site, or closed (or gone) otherwise.
    let now = farm_ids(&w);
    let (mut merged, mut closed) = (0, 0);
    for (fid, lot) in &farms0 {
        if now.iter().any(|(id, _)| id == fid) {
            continue;
        }
        let into_farm = now.iter().any(|(id, l)| w.buildings[*id].plot.lots(*l).contains(lot));
        if into_farm { merged += 1 } else { closed += 1 }
    }
    println!("  farms: {} at the start, {} at the end; of the start's, {merged} now under another farm's fields, {closed} closed or gone otherwise; {} new", farms0.len(), now.len(), now.iter().filter(|(id, _)| !farms0.iter().any(|(f, _)| f == id)).count());
    if let Ok(out) = std::env::var("ND_SAVE_OUT") {
        w.write_ron_gz(std::fs::File::create(&out).expect("create")).expect("save");
        println!("saved {out}");
    }
}
