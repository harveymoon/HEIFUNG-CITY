//! [r18-hunger] Probe: load a save and run it on day by day with the
//! numbers Harvey's status shows (hungry = satiety < 0.3, starving = two
//! hungry days and more, food sellers = grocers, bakeries and cafés with
//! nothing to sell), the population and treasury, who left over hunger,
//! and at 18:00 who the hungry are and why the empty sellers are empty.
//!
//! cargo run --profile fast -p nd_sim --example hunger_r18 -- saves/city.ron 3
//! QUIET=1 leaves out the 18:00 breakdowns.

use nd_sim::market::Resource;
use nd_sim::{BusinessKind, World};
use std::collections::BTreeMap;

const HUNGRY: f32 = 0.3;

fn food(k: BusinessKind) -> bool {
    matches!(k, BusinessKind::Grocery | BusinessKind::Bakery | BusinessKind::Cafe)
}

/// (food sellers open, empty) now.
fn sellers(w: &World) -> (u32, u32) {
    let (mut n, mut e) = (0, 0);
    for b in w.buildings.values() {
        if b.construction.is_some() {
            continue;
        }
        let Some(z) = &b.business() else { continue };
        if !food(z.kind) || z.closed {
            continue;
        }
        n += 1;
        if z.kind.recipe().outputs.iter().all(|(r, _)| z.stock_of(*r) < 1.0) {
            e += 1;
        }
    }
    (n, e)
}

fn bump(m: &mut BTreeMap<String, u32>, k: String) {
    *m.entry(k).or_default() += 1;
}

fn who(w: &World) {
    let mut m: BTreeMap<String, u32> = BTreeMap::new();
    let mut n = 0;
    for c in w.citizens.values() {
        if c.satiety >= HUNGRY {
            continue;
        }
        n += 1;
        let hh = c.household.and_then(|h| w.households.get(h));
        let pantry = hh.map_or(c.groceries, |h| h.groceries);
        let money = hh.map_or(c.savings, |h| h.money + c.savings.max(0.0));
        bump(&mut m, format!("home {}", c.home.is_some()));
        bump(&mut m, format!("tier {:?}", c.class()));
        bump(&mut m, format!("stage {:?}", c.stage()));
        bump(&mut m, format!("works {}", c.work.is_some()));
        bump(&mut m, format!("car {}", c.car.is_some()));
        bump(&mut m, format!("pantry {}", if pantry < 1.0 { "empty" } else { "some" }));
        bump(&mut m, format!("purse {}", if money < 0.0 { "<0" } else if money < 30.0 { "<30" } else if money < 200.0 { "<200" } else { ">=200" }));
        bump(&mut m, format!("hungry_days {}", c.hungry_days.min(4)));
        let act = format!("{:?}", c.activity).split(|ch: char| !ch.is_alphanumeric()).next().unwrap_or("").to_string();
        bump(&mut m, format!("activity {act}"));
        if let Some(d) = c.home.and_then(|h| w.buildings.get(h)).and_then(|b| w.lots.get(b.lot)).and_then(|l| w.districts.at(l.center)) {
            bump(&mut m, format!("~district {}", d.name));
        }
        // Distance from home to the nearest open, stocked grocer.
    }
    let fed = w.citizens.len() - n;
    println!("  18:00 hungry {n} (fed {fed}):");
    let mut v: Vec<_> = m.into_iter().collect();
    v.sort_by(|a, b| a.0.cmp(&b.0));
    let line: Vec<String> = v.iter().filter(|(k, _)| !k.starts_with('~')).map(|(k, n)| format!("{k}={n}")).collect();
    println!("    {}", line.join(" | "));
    let mut d: Vec<_> = v.iter().filter(|(k, _)| k.starts_with('~')).collect();
    d.sort_by(|a, b| b.1.cmp(&a.1));
    let d: Vec<String> = d.iter().take(8).map(|(k, n)| format!("{}={n}", &k[10..])).collect();
    println!("    by home district: {}", d.join(", "));
}

fn why_empty(w: &World) {
    let hour = w.clock.hour() as u8;
    let mut m: BTreeMap<String, u32> = BTreeMap::new();
    for b in w.buildings.values() {
        if b.construction.is_some() {
            continue;
        }
        let Some(z) = &b.business() else { continue };
        if !food(z.kind) || z.closed {
            continue;
        }
        if !z.kind.recipe().outputs.iter().all(|(r, _)| z.stock_of(*r) < 1.0) {
            continue;
        }
        let k = z.kind.label();
        bump(&mut m, format!("{k}"));
        bump(&mut m, format!("{k}: staff {}", if b.workers.is_empty() { "none" } else if b.staffing() < 0.5 { "<half" } else { ">=half" }));
        bump(&mut m, format!("{k}: open now {}", b.opening_hours().contains(hour)));
        bump(&mut m, format!("{k}: derelict {}", b.is_derelict()));
        let short: Vec<String> = z.kind.recipe().inputs.iter().filter(|(r, per)| z.stock_of(*r) < per * b.jobs as f32 * 0.25).map(|(r, _)| format!("{r:?}")).collect();
        bump(&mut m, format!("{k}: short of {}", if short.is_empty() { "nothing".into() } else { short.join("+") }));
        let inb: f32 = z.inbound.values().sum();
        bump(&mut m, format!("{k}: inbound {}", if inb < 1.0 { "none" } else { "booked" }));
        bump(&mut m, format!("{k}: money {}", if z.money < 0.0 { "<0" } else { ">=0" }));
    }
    let v: Vec<String> = m.iter().map(|(k, n)| format!("{k}={n}")).collect();
    println!("  {:02}:00 empty food sellers: {}", hour, v.join(" | "));
}

/// Where the grocers' inputs on order are, by channel: units and the mean
/// age of the order in hours (where the channel keeps it); and the inbound
/// businesses have booked that is in no channel at all (phantom).
fn pipeline(w: &World, only: Resource) {
    use std::collections::{BTreeMap, HashMap};
    let kind = |b: nd_sim::BuildingId| w.buildings.get(b).and_then(|x| x.business()).map(|z| z.kind);
    let gro = |b: nd_sim::BuildingId| kind(b) == Some(BusinessKind::Grocery);
    let now = w.clock.tick;
    let mut ch: BTreeMap<&str, (f32, u32, u64)> = BTreeMap::new();
    let mut found: HashMap<(nd_sim::BuildingId, Resource), f32> = HashMap::new();
    let mut add = |k: &'static str, c: &nd_sim::Cargo, since: Option<u64>| {
        *found.entry((c.to, c.resource)).or_default() += c.amount;
        if !gro(c.to) || c.resource != only {
            return;
        }
        let e = ch.entry(k).or_default();
        e.0 += c.amount;
        if let Some(t) = since {
            e.1 += 1;
            e.2 += now.saturating_sub(t);
        }
    };
    for q in &w.freight_queue {
        add(if q.from.is_some() { "queued lorry (local)" } else { "queued lorry (edge)" }, &q.cargo, None);
    }
    for o in &w.rail.orders {
        add("rail order", &o.cargo, Some(o.since));
    }
    for t in w.rail.trains.values() {
        for c in &t.cargo {
            add("on a train", c, None);
        }
    }
    for b in w.buildings.values() {
        for c in &b.rail_inbound {
            add("yard apron", c, None);
        }
    }
    for (_, c) in &w.ports.inbound {
        add("ship ordered", c, None);
    }
    for sh in w.ports.ships.values() {
        for c in &sh.cargo {
            add("aboard a ship", c, None);
        }
    }
    for l in &w.ports.ferry_freight {
        add("ferry", &l.cargo, Some(l.since));
    }
    for st in w.cargo_hubs.hubs.values() {
        for (k, v) in [("hub waiting", &st.waiting), ("hub trunk", &st.trunk), ("hub inbound", &st.inbound), ("hub shed", &st.ready)] {
            for l in v.iter() {
                let c = nd_sim::Cargo { from: l.buyer, to: l.buyer, resource: l.resource, amount: l.amount, price: 0.0 };
                add(k, &c, Some(l.since));
            }
        }
    }
    for a in w.airports.airports.values() {
        for l in a.cargo_waiting.iter().chain(&a.cargo_landed) {
            add("airport", &l.cargo, Some(l.since));
        }
    }
    for (_, c, _) in &w.shore.inbound {
        add("jetty", c, None);
    }
    for j in w.containers.lorries.values() {
        if let Some(c) = &j.cargo {
            add("box lorry job", c, None);
        }
    }
    for c in w.traffic.cars.values() {
        if let Some(cg) = &c.cargo {
            add("lorry on the road", cg, None);
        }
    }
    let (mut booked_g, mut phantom_g, mut booked, mut phantom) = (0.0f32, 0.0f32, 0.0f32, 0.0f32);
    let mut by_kind: BTreeMap<String, f32> = BTreeMap::new();
    let mut phantom_grocers = 0;
    for (id, b) in w.buildings.iter() {
        let Some(z) = &b.business() else { continue };
        let mut ph_here = 0.0;
        for (r, amt) in &z.inbound {
            let f = found.get(&(id, *r)).copied().unwrap_or(0.0);
            let ph = (amt - f).max(0.0);
            booked += amt;
            phantom += ph;
            ph_here += ph;
            if ph > 0.5 {
                *by_kind.entry(format!("{}:{:?}", z.kind.label(), r)).or_default() += ph;
            }
            if z.kind == BusinessKind::Grocery && *r == only {
                booked_g += amt;
                phantom_g += ph;
            }
        }
        if z.kind == BusinessKind::Grocery && ph_here > 1.0 {
            phantom_grocers += 1;
        }
    }
    let s: Vec<String> = ch.iter().map(|(k, (a, n, age))| if *n > 0 { format!("{k} {a:.0} (age {:.1} h)", *age as f32 / *n as f32 / 60.0) } else { format!("{k} {a:.0}") }).collect();
    println!("  grocers' {only:?} orders: booked {booked_g:.0}, in no channel {phantom_g:.0} ({phantom_grocers} grocers); {}", s.join(", "));
    let mut k: Vec<_> = by_kind.into_iter().collect();
    k.sort_by(|a, b| b.1.total_cmp(&a.1));
    let k: Vec<String> = k.iter().take(8).map(|(n, v)| format!("{n} {v:.0}")).collect();
    println!("  all businesses: booked {booked:.0}, in no channel {phantom:.0}; most: {}", k.join(", "));
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let src = args.get(1).cloned().expect("save path");
    let days: u32 = args.get(2).and_then(|s| s.parse().ok()).unwrap_or(3);
    let quiet = std::env::var("QUIET").is_ok();
    let mut w = World::read_save(&src).expect("load");
    let mut minds = nd_minds::RuleBasedMind::default();
    let pop0 = w.citizens.len();
    let hungry = |w: &World| w.citizens.values().filter(|c| c.satiety < HUNGRY).count();
    let starving = |w: &World| w.citizens.values().filter(|c| c.hungry_days >= 2).count();
    let (n0, e0) = sellers(&w);
    println!(
        "start: day {} {:02}:{:02} pop {pop0} treasury {:.0} hungry {} starving {} food sellers {n0} empty {e0}",
        w.clock.day(),
        w.clock.hour(),
        w.clock.minute_of_day() % 60,
        w.economy.treasury,
        hungry(&w),
        starving(&w),
    );
    if std::env::var("PIPE").is_ok() {
        why_empty(&w);
        pipeline(&w, Resource::Drinks);
        pipeline(&w, Resource::Produce);
    }
    let mut left0 = w.economy.emigrated_by;
    let mut total = vec![0u32; left0.len()];
    for _ in 0..days {
        let t0 = std::time::Instant::now();
        let (mut hs, mut hn, mut hmax, mut es, mut emax) = (0usize, 0usize, 0usize, 0u32, 0u32);
        let mut by_hour = Vec::new();
        let mut made_log: Vec<String> = Vec::new();
        let mut made_prev = 0.0f32;
        loop {
            w.tick(&mut minds);
            w.drain_events();
            let m = w.clock.minute_of_day();
            if m % 60 == 1 && std::env::var("MADE").is_ok() {
                // Grocers' hour: made against what their staff could make,
                // and why not (inputs short, no power).
                let made = w.economy.market.food.today.made;
                let (mut cap, mut lim_in, mut lim_pow, mut lim_staff, mut full) = (0.0f32, 0.0f32, 0.0f32, 0.0f32, 0.0f32);
                for b in w.buildings.values() {
                    let Some(z) = &b.business() else { continue };
                    if z.kind != BusinessKind::Grocery || z.closed || !b.operating() {
                        continue;
                    }
                    let c = b.jobs as f32 * 0.3 * 4.0;
                    cap += c;
                    let st = (b.workers.len() as f32 / b.jobs.max(1) as f32).min(1.0);
                    lim_staff += c * (1.0 - st);
                    lim_pow += c * st * (1.0 - b.powered.clamp(0.0, 1.0));
                    let mut sc = 1.0f32;
                    for (r, per) in z.kind.recipe().inputs {
                        if *r == Resource::Drinks {
                            continue;
                        }
                        let need = per * b.jobs as f32 * 0.3;
                        sc = sc.min(z.stock_of(*r) / need.max(0.001));
                    }
                    lim_in += c * st * (1.0 - sc.clamp(0.0, 1.0));
                    full += (z.stock_of(Resource::Groceries) >= 4.0 * b.jobs as f32 * 0.3 * 96.0 * 0.95) as u32 as f32;
                }
                let pw = &w.economy.power;
                made_log.push(format!("{:02}h made {:.0} cap {:.0} (staff -{:.0} power -{:.0} inputs -{:.0} full {full:.0}) grid served {:.0}% supply {:.0} demand {:.0} import {:.0} MW", m / 60, made - made_prev, cap, lim_staff, lim_pow, lim_in, pw.served * 100.0, pw.supply_mw, pw.demand_mw, pw.imported_mw));
                made_prev = made;
            }
            if m % 60 == 0 {
                let h = hungry(&w);
                let (_, e) = sellers(&w);
                hs += h;
                hn += 1;
                hmax = hmax.max(h);
                es += e;
                emax = emax.max(e);
                if m % 180 == 0 {
                    by_hour.push(format!("{:02}h {h}", m / 60));
                }
            }
            if m == 18 * 60 && !quiet {
                who(&w);
                why_empty(&w);
                if std::env::var("PIPE").is_ok() {
                    pipeline(&w, Resource::Drinks);
                    pipeline(&w, Resource::Produce);
                }
            }
            if m == 1439 {
                break;
            }
        }
        let e = &w.economy;
        let left: Vec<u32> = (0..left0.len()).map(|i| e.emigrated_by[i] - left0[i]).collect();
        for (t, l) in total.iter_mut().zip(&left) {
            *t += l;
        }
        left0 = e.emigrated_by;
        let f = e.market.food.today;
        println!(
            "day {}: pop {} treasury {:.0} | hungry mean {} max {} now {} | starving {} | left hunger {} (all {:?}) | empty food sellers mean {:.0} max {emax} | groceries made {:.0} bought {:.0} imported {:.0} | trips bare {} shut {} packed {} | meals {} | {:.0}s",
            w.clock.day(),
            w.citizens.len(),
            e.treasury,
            hs / hn.max(1),
            hmax,
            hungry(&w),
            starving(&w),
            left[0],
            left,
            es as f32 / hn.max(1) as f32,
            f.made,
            f.bought,
            f.imported,
            f.empty_shelves,
            f.shut,
            f.packed,
            e.market.meals_sold_today,
            t0.elapsed().as_secs_f32()
        );
        let food = nd_sim::concerns::Concern::Food.index();
        let fc = w.concerns.days.back().map_or(0, |d| d.counts.get(food).copied().unwrap_or(0));
        println!("  hungry by hour: {} | food complaints today {fc}", by_hour.join(", "));
        if !made_log.is_empty() {
            println!("  grocers by hour: {}", made_log.join("; "));
        }
        w.tick(&mut minds);
        w.drain_events();
    }
    println!("end: pop {pop0} -> {} ({:+}), treasury {:.0}, left by reason {:?}", w.citizens.len(), w.citizens.len() as i64 - pop0 as i64, w.economy.treasury, total);
}
