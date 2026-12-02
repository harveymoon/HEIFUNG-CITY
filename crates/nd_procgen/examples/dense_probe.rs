//! [r25-dense] A saved city run some days headless, for the density lane's
//! calibration (main against the branch, side by side): every midnight the
//! people, homes, free homes, homeless, mean rent and rent per m², the
//! treasury; at the end the people within 150 m of a named tower (Kalexa
//! Tower), cheap homes on dear land, the Stacks (and shacks, huts,
//! trailers) within 60 m of a league tower outside the Walled Quarter and
//! the Shantytown, towers and headquarters started, demolitions by cause,
//! tick time. Uses only what main has too, so the same file runs on both.
//! `cargo run --profile fast -p nd_procgen --example dense_probe -- <save.ron> [days] [tower name]`
//! `ND_SAVE_END=<file.ron>`: the city as it stands at the end.

use nd_minds::RuleBasedMind;
use nd_procgen::buildings::{building_style, BuildingRules, Style};
use nd_sim::{BuildingId, LandUse, Tier, World};
use std::collections::{BTreeMap, BTreeSet};
use std::time::Instant;

/// Floor area of a home: the plots' area x floors x 0.6 (a block covers
/// about 60% of its plot), over its homes.
fn home_m2(w: &World, id: BuildingId) -> f32 {
    let b = &w.buildings[id];
    let area: f32 = b.plot.lots(b.lot).iter().filter_map(|l| w.lots.get(*l)).map(|l| l.area()).sum();
    area * b.floors.max(1) as f32 * 0.6 / b.homes.max(1) as f32
}

fn line(w: &World) -> String {
    let (mut homes, mut free, mut rent_sum, mut rent_n, mut m2_sum) = (0u32, 0u32, 0.0f64, 0u32, 0.0f64);
    let (mut cheap_dear, mut cheap_dear_homes) = (0u32, 0u32);
    for (id, b) in w.buildings.iter() {
        if b.land_use != LandUse::Residential || !b.operating() || b.construction.is_some() {
            continue;
        }
        homes += b.homes as u32;
        free += b.free_homes() as u32;
        let n = b.households.len().min(b.homes as usize);
        rent_sum += b.rent as f64 * n as f64;
        rent_n += n as u32;
        if b.homes > 0 && b.rent > 0.0 {
            m2_sum += (b.rent / home_m2(w, id)) as f64 * n as f64;
        }
        if b.tier == Tier::Low && w.lot_value(b.lot) >= Tier::HIGH_FROM {
            cheap_dear += 1;
            cheap_dear_homes += b.homes as u32;
        }
    }
    format!(
        "day {}: pop {} homes {homes} free {free} homeless {} mean rent {:.1} rent/m2 {:.3} treasury {:.0} | low homes on high land {cheap_dear} ({cheap_dear_homes} homes)",
        w.clock.day(),
        w.citizens.len(),
        w.homeless_people(),
        rent_sum / rent_n.max(1) as f64,
        m2_sum / rent_n.max(1) as f64,
        w.economy.treasury,
    )
}

/// [r25-dense fix pass] Homes, free homes and mean rent by tier, and the
/// rent market's mean markup by tier.
fn tiers(w: &World) -> String {
    let mut t = [(0u32, 0u32, 0.0f64, 0u32); 3];
    for b in w.buildings.values() {
        if b.land_use != LandUse::Residential || !b.operating() || b.construction.is_some() {
            continue;
        }
        let x = &mut t[b.tier.index()];
        x.0 += b.homes as u32;
        x.1 += b.free_homes() as u32;
        let n = b.households.len().min(b.homes as usize);
        x.2 += b.rent as f64 * n as f64;
        x.3 += n as u32;
    }
    let names = ["Low", "Mid", "High"];
    let parts: Vec<String> = (0..3).map(|i| format!("{} {} homes {} free rent {:.1} adj {:+.2}", names[i], t[i].0, t[i].1, t[i].2 / t[i].3.max(1) as f64, w.liveability.rent_adj_mean[i])).collect();
    parts.join(" | ")
}

fn towers(w: &World) -> Vec<(BuildingId, glam::Vec2, String, f32)> {
    w.buildings.iter().filter_map(|(id, b)| b.plot.tower.as_ref().and_then(|t| w.lots.get(b.lot).map(|l| (id, l.center, b.name.clone(), t.height)))).collect()
}

fn headquarters(w: &World) -> BTreeSet<BuildingId> {
    w.buildings.keys().filter(|id| w.brand_mark(*id).is_some_and(|m| m.role == nd_sim::corp::BrandRole::Headquarters)).collect()
}

fn end_report(w: &World, tower: &str) {
    let rules = BuildingRules::default();
    let ts = towers(w);
    // People living within 150 m of the named tower.
    if let Some((_, p, name, h)) = ts.iter().find(|t| t.2.contains(tower)) {
        let (mut people, mut low_blocks, mut nearest_low) = (0usize, 0usize, f32::MAX);
        for b in w.buildings.values() {
            let Some(l) = w.lots.get(b.lot) else { continue };
            let d = l.center.distance(*p);
            if d <= 150.0 && b.land_use == LandUse::Residential {
                people += b.residents.len();
                if b.tier == Tier::Low && b.plot.tower.is_none() {
                    low_blocks += 1;
                    nearest_low = nearest_low.min(d);
                }
            }
        }
        println!("{name} ({h:.0} m) at ({:.0}, {:.0}): {people} people living within 150 m; {low_blocks} low-tier blocks there, nearest {nearest_low:.0} m", p.x, p.y);
    } else {
        println!("no tower named like '{tower}'");
    }
    // The bottom-tier looks within 60 m of a league tower, outside the
    // Walled Quarter and the Shantytown.
    let mut near: BTreeMap<String, u32> = BTreeMap::new();
    let mut exempt = 0;
    let mut list = Vec::new();
    for (id, b) in w.buildings.iter() {
        if b.land_use != LandUse::Residential || b.plot.tower.is_some() || b.is_tenant() {
            continue;
        }
        let Some(l) = w.lots.get(b.lot) else { continue };
        let Some((_, _, tname, th)) = ts.iter().filter(|t| t.0 != id).map(|t| (t.0, t.1.distance(l.center), &t.2, t.3)).filter(|t| t.1 <= 60.0).min_by(|a, b| a.1.total_cmp(&b.1)).map(|t| (t.0, t.1, t.2.clone(), t.3)) else { continue };
        let Some(style) = building_style(w, id, &rules, None) else { continue };
        if !matches!(style, Style::Stacks | Style::Shacks | Style::Huts | Style::TrailerPark) {
            continue;
        }
        let story = w.district_of_lot(b.lot).and_then(|d| d.story);
        if matches!(story, Some(nd_sim::stories::Story::WalledQuarter | nd_sim::stories::Story::Shantytown)) {
            exempt += 1;
            continue;
        }
        *near.entry(format!("{style:?}")).or_default() += 1;
        list.push(format!("    '{}' {:?} {} fl by '{tname}' ({th:.0} m), boxes {}", b.name, style, b.floors, w.containers.homes.contains_key(&id)));
    }
    println!("bottom-tier looks within 60 m of a league tower (not Walled Quarter / Shantytown): {near:?}; in those two districts: {exempt}");
    // [r25-dense fix pass] ... and on high-value land anywhere (flag 10).
    let (mut dear, mut dear_q, mut dear_boxes) = (BTreeMap::<String, u32>::new(), 0u32, 0u32);
    for (id, b) in w.buildings.iter() {
        if b.land_use != LandUse::Residential || b.plot.tower.is_some() || b.is_tenant() || w.lot_value(b.lot) < Tier::HIGH_FROM {
            continue;
        }
        let Some(style) = building_style(w, id, &rules, None) else { continue };
        if !matches!(style, Style::Stacks | Style::Shacks | Style::Huts | Style::TrailerPark) {
            continue;
        }
        let story = w.district_of_lot(b.lot).and_then(|d| d.story);
        let quarter = matches!(story, Some(nd_sim::stories::Story::WalledQuarter | nd_sim::stories::Story::Shantytown)) || matches!(b.look, Some(nd_sim::districts::Look::Kowloon | nd_sim::districts::Look::Patchwork));
        if quarter {
            dear_q += 1;
            continue;
        }
        dear_boxes += w.containers.homes.contains_key(&id) as u32;
        *dear.entry(format!("{style:?}")).or_default() += 1;
    }
    println!("bottom-tier looks on high-value land (not Walled Quarter / Shantytown): {dear:?} (of them built of boxes {dear_boxes}); in those two: {dear_q}");
    for l in list.iter().take(20) {
        println!("{l}");
    }
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let days: u64 = args.get(2).and_then(|s| s.parse().ok()).unwrap_or(1);
    let tower = args.get(3).cloned().unwrap_or_else(|| "Kalexa".into());
    let mut w = World::from_save_bytes(&std::fs::read(&args[1]).unwrap()).expect("load");
    let mut m = RuleBasedMind::default();
    println!("load {}", line(&w));
    println!("load tiers {}", tiers(&w));
    println!("load stats {:?}", w.estate.stats);
    end_report(&w, &tower);
    let towers0: BTreeSet<BuildingId> = towers(&w).into_iter().map(|t| t.0).collect();
    let hq0 = headquarters(&w);
    let end = w.clock.day() + days;
    let (mut ticks, mut worst, mut spent) = (0u64, 0.0f64, 0.0f64);
    let mut day = w.clock.day();
    let mut started: BTreeMap<String, u32> = BTreeMap::new();
    let mut down_now: BTreeSet<BuildingId> = w.buildings.iter().filter(|(_, b)| b.demolition.is_some()).map(|(id, _)| id).collect();
    let (mut homeless_sum, mut homeless_max, mut days_n) = (0usize, 0usize, 0usize);
    let (mut new_towers, mut new_hq) = (BTreeSet::new(), BTreeSet::new());
    while w.clock.day() < end {
        let t = Instant::now();
        w.tick(&mut m);
        let el = t.elapsed().as_secs_f64() * 1000.0;
        w.events.clear();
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
            if day % 5 == 0 {
                println!("  tiers {}", tiers(&w));
            }
            let h = w.homeless_people();
            homeless_sum += h;
            homeless_max = homeless_max.max(h);
            days_n += 1;
            for t in towers(&w) {
                if !towers0.contains(&t.0) && new_towers.insert(t.0) {
                    println!("  tower started: '{}' {:.0} m at ({:.0}, {:.0})", t.2, t.3, t.1.x, t.1.y);
                }
            }
            for h in headquarters(&w) {
                if !hq0.contains(&h) && new_hq.insert(h) {
                    println!("  headquarters started: '{}' {} fl", w.buildings[h].name, w.buildings[h].floors);
                }
            }
        }
    }
    let ms = spent / ticks.max(1) as f64;
    if let Ok(out) = std::env::var("ND_SAVE_END") {
        let f = std::fs::File::create(&out).expect("create save");
        w.write_ron_gz(std::io::BufWriter::new(f)).expect("write save");
        println!("saved {out}");
    }
    println!("after {days} days: {ms:.2} ms a tick (worst {worst:.0}); towers started {}, headquarters started {}", new_towers.len(), new_hq.len());
    println!("demolitions started (each building once): {started:?}; homeless mean {:.1} max {homeless_max} last {}", homeless_sum as f64 / days_n.max(1) as f64, w.homeless_people());
    println!("end {}", line(&w));
    println!("end tiers {}", tiers(&w));
    println!("end stats {:?}", w.estate.stats);
    end_report(&w, &tower);
}
