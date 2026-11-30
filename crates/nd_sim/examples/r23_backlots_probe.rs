//! [r23-backlots] Backland census of a saved city, then a run: how many
//! landlocked lots and parcels there are, how many touch a building that
//! could use them, and how many are taken each game day (and by what).
//! Not part of the game.
//!
//! `cargo run --profile fast -p nd_sim --example r23_backlots_probe -- <save.ron> [days]`
use nd_sim::estate::lots_touch;
use nd_sim::LandUse;

fn census(w: &nd_sim::World) {
    let lots: Vec<_> = w.lots.iter().collect();
    let empty_back: Vec<_> = lots.iter().filter(|(_id, l)| l.landlocked && l.building.is_none() && w.back_lot_use(*_id).is_none() && l.park.is_none() && l.land_use != LandUse::Park && !l.shore.beach).collect();
    let area: f32 = empty_back.iter().map(|(_, l)| l.area()).sum();
    let (mut any, mut biz, mut res, mut same, mut same_biz) = (0, 0, 0, 0, 0);
    let mut by_use = std::collections::BTreeMap::new();
    for (_, l) in &empty_back {
        *by_use.entry(l.land_use.label()).or_insert(0) += 1;
        let mut t = (false, false, false, false, false);
        for (_, m) in &lots {
            let Some(b) = m.building.and_then(|b| w.buildings.get(b)) else { continue };
            if b.is_special() || m.center.distance(l.center) > 160.0 || !lots_touch(l, m) {
                continue;
            }
            t.0 = true;
            let has_biz = b.business.as_ref().is_some_and(|z| !z.closed);
            t.1 |= has_biz;
            t.2 |= b.homes > 0;
            t.3 |= m.land_use == l.land_use;
            t.4 |= has_biz && m.land_use == l.land_use;
        }
        any += t.0 as u32;
        biz += t.1 as u32;
        res += t.2 as u32;
        same += t.3 as u32;
        same_biz += t.4 as u32;
    }
    println!(
        "  empty landlocked lots {} ({:.1} ha) by use {:?}; touching a building {any}, a business {biz}, homes {res}, a building of the same use {same}, a business of the same use {same_biz}",
        empty_back.len(),
        area / 10_000.0,
        by_use
    );
    // Why the businesses next door have not bought (first reason word).
    let mut why = std::collections::BTreeMap::new();
    for (id, _) in &empty_back {
        for n in w.back_lot_neighbours(*id) {
            if w.buildings[n.building].business.is_none() {
                continue;
            }
            let k = n.why_not.as_deref().map_or("ready".to_string(), |s| s.split_whitespace().take(if s.contains("$") { 2 } else { 4 }).collect::<Vec<_>>().join(" "));
            *why.entry(format!("{} {}", n.use_.label(), k)).or_insert(0) += 1;
        }
    }
    println!("  businesses next to backland: {why:?}");
    let used_back = lots.iter().filter(|(_, l)| l.landlocked && l.building.is_some()).count();
    println!("  landlocked lots in use (a building's plot) {used_back}");
    // Unzoned backland parcels.
    let built: Vec<_> = lots.iter().filter(|(_, l)| l.building.is_some()).map(|(_, l)| l).collect();
    let mut n = 0;
    let mut touch = 0;
    let mut touch_biz = 0;
    for p in &w.parcels.parcels {
        if p.lot.is_some() || p.land_use.is_some() || !p.landlocked() || p.rough {
            continue;
        }
        n += 1;
        let mut t = (false, false);
        for m in &built {
            if m.center.distance(p.center) > 160.0 || nd_sim::geom::shared_boundary(&p.polygon, &m.polygon) < 3.0 {
                continue;
            }
            t.0 = true;
            t.1 |= m.building.and_then(|b| w.buildings.get(b)).is_some_and(|b| b.business.is_some());
        }
        touch += t.0 as u32;
        touch_biz += t.1 as u32;
    }
    println!("  unzoned landlocked parcels {n}; touching a built lot {touch}, a business's lot {touch_biz}");
}

/// Why so many firms "lost money": every open business with a week of
/// books, how many lost on the last day, on any of the last three, over
/// the week; which day back the losses fall on; the worst kinds.
fn books(w: &nd_sim::World) {
    let (mut n, mut last, mut any3, mut week, mut lumpy) = (0, 0, 0, 0, 0);
    let mut by_day = [0u32; 7];
    let mut kinds: std::collections::BTreeMap<&str, (u32, u32, u32)> = Default::default();
    for (_, b) in w.buildings.iter() {
        let Some(z) = &b.business else { continue };
        if z.closed || !b.operating() || z.books.len() < 7 {
            continue;
        }
        n += 1;
        let k = z.books.len();
        let lost = |d: &nd_sim::market::DayBook| d.revenue < d.spend;
        let l3 = z.books[k - 3..].iter().any(lost);
        let (r, s) = z.books[k - 7..].iter().fold((0.0, 0.0), |(r, s), d| (r + d.revenue, s + d.spend));
        last += lost(&z.books[k - 1]) as u32;
        any3 += l3 as u32;
        week += (r < s) as u32;
        lumpy += (l3 && r >= s) as u32;
        for i in 0..7 {
            by_day[i] += lost(&z.books[k - 1 - i]) as u32;
        }
        let e = kinds.entry(z.kind.label()).or_default();
        e.0 += 1;
        e.1 += l3 as u32;
        e.2 += (r < s) as u32;
    }
    println!("  books: {n} open firms with a week of books; lost on the last day {last}, on one of the last 3 {any3}, over the week {week}; a slack day in 3 but paid its way over the week {lumpy}; losers by days back {by_day:?}");
    let mut v: Vec<_> = kinds.into_iter().collect();
    v.sort_by_key(|(_, e)| std::cmp::Reverse(e.1));
    let top: Vec<String> = v.iter().take(10).map(|(k, e)| format!("{k} {}/{}/{}", e.1, e.2, e.0)).collect();
    println!("  kinds (a loss in 3 days / week loss / firms): {}", top.join(", "));
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let mut w = nd_sim::World::read_save(&args[1]).expect("load");
    let days: u64 = args.get(2).and_then(|s| s.parse().ok()).unwrap_or(0);
    let mut minds = nd_minds::RuleBasedMind::default();
    println!("day {} pop {} treasury {:.0}", w.clock.day(), w.citizens.len(), w.economy.treasury);
    census(&w);
    books(&w);
    let start = w.clock.day();
    while w.clock.day() < start + days {
        let s0 = w.estate.stats.clone();
        let p0 = w.vehicles.market.stats.back_lots_total;
        let back0: std::collections::BTreeSet<_> = w.lots.iter().filter(|(_, l)| l.landlocked && l.building.is_none()).map(|(id, _)| id).collect();
        let d = w.clock.day();
        let t = std::time::Instant::now();
        while w.clock.day() == d {
            w.tick(&mut minds);
        }
        let s = &w.estate.stats;
        let taken: Vec<String> = back0
            .iter()
            .filter_map(|id| w.lots.get(*id).and_then(|l| l.building).and_then(|b| w.buildings.get(b)).map(|b| format!("{} ({})", b.name, b.business.as_ref().map_or("homes", |z| z.kind.label()))))
            .collect();
        println!(
            "day {}: pop {} treasury {:.0} | backland taken {} [{}] | site plots +{} backland +{} merges +{} car-park back lots +{} | {:.0}s",
            w.clock.day(),
            w.citizens.len(),
            w.economy.treasury,
            taken.len(),
            taken.join(", "),
            s.site_plots_total - s0.site_plots_total,
            s.backland_plots_total - s0.backland_plots_total,
            s.merges_total - s0.merges_total,
            w.vehicles.market.stats.back_lots_total - p0,
            t.elapsed().as_secs_f32()
        );
        println!("  back plots: {}", w.backland_summary());
    }
    if days > 0 {
        census(&w);
        for (lid, r) in w.estate.backlots.iter() {
            let (Some(l), Some(b)) = (w.lots.get(*lid), w.buildings.get(r.by)) else { continue };
            println!("  back plot at ({:.0},{:.0}) {:.0} m2: {} of {} ({})", l.center.x, l.center.y, l.area(), r.use_.label(), b.name, b.business.as_ref().map_or("homes", |z| z.kind.label()));
        }
    }
    if let Ok(out) = std::env::var("ND_SAVE_OUT") {
        w.write_ron_gz(std::fs::File::create(&out).expect("create")).expect("save");
        println!("saved {out}");
    }
}
