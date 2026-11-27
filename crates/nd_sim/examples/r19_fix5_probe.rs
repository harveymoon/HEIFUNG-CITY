//! [r19-fix5] Probe for bug-fix batch 5: bus lines' per-stop ridership
//! after load and over a day (QA13), and beach visits on a cold day (QA12).
//! Not part of the game.
//!
//! cargo run --profile fast -p nd_sim --example r19_fix5_probe -- lines <save.ron> [hours]
//! cargo run --profile fast -p nd_sim --example r19_fix5_probe -- beach <save.ron> [hours] [cold]
use nd_sim::citizens::Activity;
use nd_sim::{CitizenId, World};
use std::collections::{BTreeMap, HashMap, HashSet};

fn lines(w: &World) {
    println!("day {} {:02}:{:02}", w.clock.day(), w.clock.hour(), w.clock.minute_of_day() % 60);
    for (_, r) in &w.transit.routes {
        let on_t: u32 = r.stops.iter().map(|s| s.stats.on_today).sum();
        println!("  {:24} stops {:2} riders today {:5} yday {:5} | stops on today {:5} on yday {:5}", r.name, r.stops.len(), r.riders_today, r.riders_yesterday, on_t, r.boardings_yesterday());
    }
}

fn at_beach(w: &World, c: &nd_sim::citizens::Citizen) -> Option<nd_sim::BuildingId> {
    let b = match &c.activity {
        Activity::Sitting { park, .. } => *park,
        Activity::Visiting(b) => *b,
        _ => return None,
    };
    w.shore.beach_anchor(b)
}

fn beach_report(w: &mut World, minds: &mut nd_minds::RuleBasedMind, end: u64) {
    let mut heading: HashMap<CitizenId, String> = HashMap::new();
    let mut there: HashSet<CitizenId> = HashSet::new();
    let mut arrivals: BTreeMap<String, u32> = BTreeMap::new();
    let mut total = 0u32;
    while w.clock.tick < end {
        w.tick(minds);
        let mut now: HashSet<CitizenId> = HashSet::new();
        for (id, c) in w.citizens.iter() {
            match &c.activity {
                Activity::Traveling { to: Some(b), purpose, .. } | Activity::Driving { to: Some(b), purpose, .. } if w.shore.beach_anchor(*b).is_some() => {
                    heading.insert(id, format!("{purpose:?}"));
                }
                _ => {}
            }
            if at_beach(w, c).is_some() {
                now.insert(id);
                if !there.contains(&id) {
                    total += 1;
                    *arrivals.entry(heading.get(&id).cloned().unwrap_or_else(|| "unknown".into())).or_default() += 1;
                }
            }
        }
        there = now;
        if w.clock.tick % 120 == 0 {
            println!("  day {} {:02}:00 {:5.1} C {:7} appeal {:.2} | at beaches now {:4} | arrivals so far {:5}", w.clock.day(), w.clock.hour(), w.weather.temp_c, w.weather.spell.label(), w.beach_appeal_now(), there.len(), total);
        }
    }
    println!("beach arrivals {total} by purpose: {arrivals:?}");
}

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let mode = a.get(1).cloned().unwrap_or_default();
    let src = a.get(2).cloned().expect("save path");
    let hours: u64 = a.get(3).and_then(|s| s.parse().ok()).unwrap_or(24);
    let mut w = World::read_save(&src).expect("load");
    let mut minds = nd_minds::RuleBasedMind::default();
    let end = w.clock.tick + hours * 60;
    match mode.as_str() {
        "lines" => {
            lines(&w);
            while w.clock.tick < end {
                w.tick(&mut minds);
                if w.clock.tick % (6 * 60) == 0 {
                    lines(&w);
                }
            }
        }
        "beach" => {
            // `cold`: the map's climate made Volcanic (about 3 C), so a
            // cold day whatever the save's own weather.
            if a.get(4).is_some_and(|s| s == "cold") {
                w.landscape.params.climate = nd_sim::landscape::Climate::Volcanic;
                w.weather.climate = nd_sim::landscape::Climate::Volcanic;
                w.weather.temp_c = w.weather.temp_at(w.clock.hour() as f32);
            }
            beach_report(&mut w, &mut minds, end);
        }
        _ => println!("modes: lines, beach"),
    }
    println!("end: people {} treasury {:.0}", w.citizens.len(), w.economy.treasury);
}
