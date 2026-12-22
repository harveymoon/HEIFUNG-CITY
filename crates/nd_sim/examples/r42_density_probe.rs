//! [r42-density] Probe: loads a city (`save.ron` or `demo[:seed]`), runs it
//! `DAYS` days and prints one line a midnight (people, homes, jobs, floor
//! area a job, heights, density, shops in reach, money), and at the start
//! and the end the floor area per job of every kind of business.
//! `SAVE=path` writes the city at the end.

use nd_sim::buildings::BuildingId;
use nd_sim::{LandUse, World, WorldConfig};
use std::collections::BTreeMap;

fn load(city: &str) -> World {
    if let Some(rest) = city.strip_prefix("demo") {
        let seed = rest.strip_prefix(':').and_then(|s| s.parse().ok()).unwrap_or(WorldConfig::default().seed);
        let mut w = World::new(WorldConfig { seed, ..Default::default() });
        nd_sim::scenarios::demo_district(&mut w);
        return w;
    }
    World::read_save(city).expect("load")
}

/// Business floor of `b`: units let and to let count apart.
fn kinds(w: &World, title: &str) {
    println!("-- {title}: open businesses: kind, places, floor m2, posts, filled, m2 a post, posts a place (min/max)");
    let mut t: BTreeMap<String, (u32, f64, u32, u32, u16, u16)> = BTreeMap::new();
    for (id, b) in w.buildings.iter() {
        let Some(z) = b.business().filter(|z| !z.closed && b.operating()) else { continue };
        let _: BuildingId = id;
        let e = t.entry(format!("{:?}/{:?}", b.land_use, z.kind)).or_insert((0, 0.0, 0, 0, u16::MAX, 0));
        e.0 += 1;
        e.1 += w.business_area(id) as f64;
        e.2 += b.jobs as u32;
        e.3 += b.workers.len() as u32;
        e.4 = e.4.min(b.jobs);
        e.5 = e.5.max(b.jobs);
    }
    for (k, v) in t {
        println!("   {k:<34} {:>4} {:>9.0} {:>6} {:>6} {:>8.1}  {}/{}", v.0, v.1, v.2, v.3, v.1 / v.2.max(1) as f64, v.4, v.5);
    }
}

fn line(w: &World, secs: f32) {
    let e = &w.economy;
    let (mut n, mut fl, mut top, mut tall) = (0u32, 0u32, 0u8, 0u32);
    let (mut office_m2, mut office_jobs, mut mixed, mut homes_b) = (0.0f64, 0u32, 0u32, 0u32);
    let mut shops: Vec<glam::Vec2> = Vec::new();
    for (id, b) in w.buildings.iter() {
        if !b.operating() {
            continue;
        }
        let at = w.lots.get(b.lot).map(|l| l.center);
        if let Some(z) = b.business().filter(|z| !z.closed) {
            if z.kind == nd_sim::BusinessKind::Office {
                office_m2 += w.business_area(id) as f64;
                office_jobs += b.jobs as u32;
            }
            if !b.workers.is_empty() && (z.sells(nd_sim::market::Resource::Groceries) || z.sells(nd_sim::market::Resource::BakedGoods)) {
                shops.extend(at);
            }
        }
        if b.is_tenant() || b.is_special() || matches!(b.land_use, LandUse::Park | LandUse::Industrial) {
            continue;
        }
        n += 1;
        fl += b.floors as u32;
        tall += (b.floors >= 20) as u32;
        top = top.max(b.floors);
        if b.land_use == LandUse::Residential {
            homes_b += 1;
            mixed += b.units.iter().any(|u| u.shopfront && !u.vacant()) as u32;
        }
    }
    let (mut res, mut reach) = (0u32, 0u32);
    let mut cells: BTreeMap<(i32, i32), (u32, u32)> = BTreeMap::new();
    for b in w.buildings.values() {
        let Some(at) = w.lots.get(b.lot).map(|l| l.center) else { continue };
        let c = cells.entry(((at.x / 64.0).floor() as i32, (at.y / 64.0).floor() as i32)).or_default();
        c.0 += b.residents.len() as u32;
        c.1 += b.workers.len() as u32;
        res += b.residents.len() as u32;
        if shops.iter().any(|s| s.distance(at) <= 300.0) {
            reach += b.residents.len() as u32;
        }
    }
    let top25 = |f: &dyn Fn(&(u32, u32)) -> u32| {
        let mut v: Vec<u32> = cells.values().map(f).collect();
        v.sort_unstable_by(|a, b| b.cmp(a));
        v.iter().take(25).sum::<u32>() as f32 / (25.0 * 0.4096)
    };
    let closed = w.economy.market.closed_total;
    let mut why: BTreeMap<&str, (u32, u32)> = BTreeMap::new();
    for b in w.buildings.values() {
        if let Some(d) = &b.demolition { let x = why.entry(d.reason.key()).or_default(); x.0 += 1; x.1 += (d.land_use == LandUse::Residential) as u32; }
    }
    let pods: Vec<u8> = w.buildings.values().filter(|b| b.plot.form == Some(nd_sim::estate::Form::PodiumTower)).map(|b| b.floors).collect();
    let up = w.buildings.values().filter(|b| b.plot.form == Some(nd_sim::estate::Form::PodiumTower) && b.operating()).count();
    let tall_lots = w.lots.keys().filter(|l| w.tall_floors_at(*l).is_some()).count();
    let mut plans: BTreeMap<&str, u32> = BTreeMap::new();
    for l in w.lots.keys().filter(|l| w.tall_floors_at(*l).is_some()) {
        *plans.entry(w.podium_plan(l).map_or_else(|e| e, |_| "tower")).or_default() += 1;
    }
    println!("        plans {plans:?}");
    use nd_sim::BusinessKind as K;
    let shops: Vec<String> = [K::Grocery, K::Bakery, K::GadgetShop, K::Diner, K::NoodleBar, K::PizzaPlace, K::BubbleTea]
        .iter()
        .map(|k| {
            let v: Vec<&nd_sim::buildings::Building> = w.buildings.values().filter(|b| b.operating() && b.business().is_some_and(|z| z.kind == *k && !z.closed)).collect();
            let sites = w.buildings.values().filter(|b| b.construction.is_some() && b.business().is_some_and(|z| z.kind == *k && !z.closed)).count();
            let full = k.recipe().outputs.first().map_or(0.0, |(r, per)| {
                let (stock, day) = v.iter().fold((0.0, 0.0), |a, b| (a.0 + b.business().map_or(0.0, |z| z.stock_of(*r)), a.1 + per * b.jobs as f32 * nd_sim::market::JOB_RATE * 24.0));
                stock / f32::max(day, 1e-3)
            });
            format!("{k:?} {}x{:.1} cover {:.2} sites {sites} stock {full:.2}", v.len(), v.iter().map(|b| b.jobs as f32).sum::<f32>() / v.len().max(1) as f32, w.economy.cover_of(*k).unwrap_or(0.0))
        })
        .collect();
    let empty = w.buildings.values().filter(|b| b.land_use == LandUse::Residential && b.operating()).map(|b| b.units.iter().filter(|u| u.shopfront && u.vacant()).count()).sum::<usize>();
    println!("        shops {} | empty shopfronts under homes {empty} let {} | demand {:.2} hungry town {}", shops.join(", "), w.economy.market.tenants_let_total, w.economy.demand_for(LandUse::Commercial), w.food_need.town_hungry());
    let why: Vec<String> = nd_sim::economy::LeaveReason::ALL.iter().map(|r| format!("{r:?} {}", w.economy.left_for(*r))).collect();
    let mut tiers = [[0u32; 3]; 2];
    for b in w.buildings.values().filter(|b| b.land_use == LandUse::Residential && b.operating()) {
        tiers[0][b.tier.index()] += b.homes as u32;
        tiers[1][b.tier.index()] += b.free_homes() as u32;
    }
    println!("        left {} | priced out {} waiting {} | homes by tier {:?} free {:?} | rent {:?} | wages adj {:?}", why.join(" "), w.economy.priced_out_total, w.economy.waiting_immigrants, tiers[0], tiers[1], w.economy.avg_rent.map(|r| r.round()), w.liveability.wage_adj.iter().map(|x| (x * 100.0).round() / 100.0).collect::<Vec<_>>());
    println!("        coming down {why:?} | podium towers {} ({up} open) floors {:?}..{:?} | tall lots {tall_lots} | homes wanted {:.0} offices wanted {} desks room {} opened {} closed {} | hungry {:.0}%",
        pods.len(), pods.iter().min(), pods.iter().max(), w.homes_wanted(), w.offices_wanted(), w.economy.posts_room, w.job_growth.posts_opened_total, w.job_growth.posts_closed_total,
        w.citizens.values().filter(|c| c.satiety < 0.2).count() as f32 * 100.0 / w.citizens.len().max(1) as f32);
    println!(
        "day {:3} pop {:6} homes {:6} free {:5} | jobs {:6} free {:5} jobless {:4.1}% | office {:6} at {:5.1} m2 | floors top {:3} mean {:4.1} 20+ {:3} | res/ha {:5.0} work/ha {:5.0} | shop300 {:3.0}% mixed {}/{} | treasury {:>10.0} | homeless {} left {} closed {} sites {} | {:.0} s",
        w.clock.day(), w.citizens.len(), e.homes_total, e.homes_free, e.jobs_permanent, e.jobs_free, e.unemployment_share() * 100.0,
        office_jobs, office_m2 / office_jobs.max(1) as f64, top, fl as f32 / n.max(1) as f32, tall,
        top25(&|c| c.0), top25(&|c| c.1), reach as f32 * 100.0 / res.max(1) as f32, mixed, homes_b, e.treasury, w.homeless_people(), e.emigrated_total, closed, e.sites, secs
    );
}

/// The ground buildings stand on: by district look and land use, the lots,
/// their area, value, pressure floors and height cap (quantiles).
fn ground(w: &World) {
    let q = |v: &mut Vec<f32>, f: f32| { v.sort_by(|a, b| a.total_cmp(b)); v.get(((v.len().max(1) - 1) as f32 * f) as usize).copied().unwrap_or(0.0) };
    let mut t: BTreeMap<String, [Vec<f32>; 5]> = BTreeMap::new();
    for (id, l) in w.lots.iter() {
        if !l.usable() || !matches!(l.land_use, LandUse::Residential | LandUse::Commercial) { continue; }
        let look = l.building.and_then(|b| w.buildings.get(b)).and_then(|b| b.look);
        let vac = if l.building.is_none() { "vacant" } else { "built" };
        let d = w.district_of_lot(id).map_or("-".to_string(), |d| format!("{:?}", d.story));
        let e = t.entry(format!("{d} {look:?} {:?} {vac}", l.land_use)).or_default();
        e[0].push(l.area());
        e[1].push(w.lot_value(id));
        e[2].push(w.pressure_floors(id) as f32);
        e[3].push(w.height_cap(id) as f32);
        e[4].push(w.land_density_at(l.center));
    }
    let c = w.court_parcels();
    let open: f32 = w.parcels.parcels.iter().filter(|p| p.lot.is_none() && p.landlocked()).map(|p| p.area).sum();
    println!("-- courts: {} of {:.0} m2 (all landlocked unzoned {open:.0} m2)", c.len(), c.iter().map(|i| w.parcels.parcels[*i].area).sum::<f32>());
    let d = w.dense_ground();
    let v: Vec<f32> = w.lots.values().filter(|l| l.building.is_none() && l.park.is_none() && d.encloses(l.center, l.area())).map(|l| l.area()).collect();
    println!("-- empty lots in dense blocks: {} of {:.0} m2", v.len(), v.iter().sum::<f32>());
    println!("-- lots: story look use | n | area p10 p50 p90 | value p10 p50 p90 max | pressure floors p50 p90 max | height cap p50 p90 max | density p50 p90 max");
    for (k, mut v) in t {
        let n = v[0].len();
        let mut out = String::new();
        for (i, qs) in [vec![0.1, 0.5, 0.9], vec![0.1, 0.5, 0.9, 1.0], vec![0.5, 0.9, 1.0], vec![0.5, 0.9, 1.0], vec![0.5, 0.9, 1.0]].iter().enumerate() {
            out.push_str(" |");
            for f in qs { out.push_str(&format!(" {:.*}", if i == 1 { 2 } else { 0 }, q(&mut v[i], *f))); }
        }
        println!("   {k:<60} {n:>4}{out}");
    }
}

fn main() {
    let src = std::env::args().nth(1).expect("city");
    let mut w = load(&src);
    let mut minds = nd_minds::RuleBasedMind::default();
    let days: u64 = std::env::var("DAYS").ok().and_then(|s| s.parse().ok()).unwrap_or(1);
    println!("== {src}: day {}, {} people", w.clock.day(), w.citizens.len());
    kinds(&w, "at load");
    line(&w, 0.0);
    if std::env::var("GROUND").is_ok() {
        ground(&w);
        return;
    }
    let t0 = std::time::Instant::now();
    let end = w.clock.tick + days * 1440;
    while w.clock.tick < end {
        w.tick(&mut minds);
        w.drain_events();
        if w.clock.tick % 1440 == 1 || w.clock.tick == end {
            line(&w, t0.elapsed().as_secs_f32());
        }
    }
    kinds(&w, "at the end");
    println!("mean tick {:.1} ms", t0.elapsed().as_secs_f32() * 1000.0 / (days * 1440) as f32);
    if let Ok(p) = std::env::var("SAVE") {
        std::fs::write(&p, w.to_save_ron().expect("ron")).expect("write");
    }
}
