//! [r19-fix6] Probe for QA3-8: out-of-town ambulance calls on a saved city.
//! Counts medical calls a day by how they were answered (the city's own
//! ambulance, mutual aid while all were busy, no road from a free unit, no
//! ambulance at all), repeat calls for one person, and the fees. Not part
//! of the game.
//!
//! cargo run --profile fast -p nd_sim --example r19_fix6_probe -- <save.ron> [hours]
use nd_sim::services::{IncidentKind, UnitKind};
use nd_sim::World;
use nd_sim::citizens::TravelMode;
use std::collections::{BTreeMap, HashMap, HashSet};

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let src = a.get(1).cloned().expect("save path");
    let hours: u64 = a.get(2).and_then(|s| s.parse().ok()).unwrap_or(24);
    let mut w = World::read_save(&src).expect("load");
    let mut minds = nd_minds::RuleBasedMind::default();
    let end = w.clock.tick + hours * 60;
    println!("day {} {:02}:00 people {} treasury {:.0}", w.clock.day(), w.clock.hour(), w.citizens.len(), w.economy.treasury);
    for (id, b) in &w.buildings {
        if let Some(s) = b.service {
            if s.kind.unit_kind() == Some(UnitKind::Ambulance) {
                let units = w.services.units.values().filter(|u| u.station == id).count();
                println!("  {} {:?} {:?} operating {} workers {} units {} crewed {}", b.name, s.kind, s.tier, b.operating(), b.workers.len(), units, w.crewed_units(id));
            }
        }
    }
    let mut seen: HashSet<u32> = HashSet::new();
    let mut how: BTreeMap<String, u32> = BTreeMap::new();
    let mut per_person: HashMap<nd_sim::CitizenId, u32> = HashMap::new();
    let mut on_road = 0u32;
    let mut fees = 0.0f32;
    let mut out_calls = 0u32;
    let (mut mutual, mut unreach) = (0u32, 0u32);
    let mut busy_minutes = 0u32;
    let mut modes: BTreeMap<String, u32> = BTreeMap::new();
    let (mut crashes, mut ped_hits) = (0u32, 0u32);
    while w.clock.tick < end {
        let (c0, p0) = (w.driving.crashes_today, w.peds.collisions_today);
        let before = (w.services.stats.out_of_town_calls_today, w.services.stats.out_of_town_fees_today, w.services.stats.mutual_aid_today, w.services.stats.unreachable_today);
        w.tick(&mut minds);
        if w.driving.crashes_today >= c0 {
            crashes += w.driving.crashes_today - c0;
        }
        if w.peds.collisions_today >= p0 {
            ped_hits += w.peds.collisions_today - p0;
        }
        let s = &w.services.stats;
        if s.out_of_town_calls_today >= before.0 {
            out_calls += s.out_of_town_calls_today - before.0;
            fees += s.out_of_town_fees_today - before.1;
            mutual += s.mutual_aid_today.saturating_sub(before.2);
            unreach += s.unreachable_today.saturating_sub(before.3);
        }
        let amb_free = w.services.units.values().filter(|u| u.kind == UnitKind::Ambulance && u.incident.is_none()).count();
        if amb_free == 0 {
            busy_minutes += 1;
        }
        for i in w.services.active() {
            if i.kind != IncidentKind::Medical || i.dispatched.is_none() || !seen.insert(i.id) {
                continue;
            }
            let k = if i.outside { i.unit_name.clone().unwrap_or_default() } else { format!("own {:?}", i.via) };
            *how.entry(k).or_default() += 1;
            if i.on_road {
                on_road += 1;
                let m = i.citizen.and_then(|c| w.citizens.get(c)).map(|c| format!("{:?}", c.mode)).unwrap_or_else(|| "gone".into());
                *modes.entry(m).or_default() += 1;
            }
            if let Some(c) = i.citizen {
                *per_person.entry(c).or_default() += 1;
            }
        }
        if w.clock.tick % (6 * 60) == 0 {
            println!("  day {} {:02}:00 medical dispatched {} | out-of-town calls {} (mutual {} unreachable {}) fees {:.0} | ambulances all busy {} min", w.clock.day(), w.clock.hour(), seen.len(), out_calls, mutual, unreach, fees, busy_minutes);
        }
    }
    println!("crashes {crashes}, pedestrians hit {ped_hits}; crash patients by travel mode {modes:?}");
    let _ = TravelMode::Walk;
    let repeats = per_person.values().filter(|n| **n > 1).count();
    println!("medical calls dispatched {} (crash victims {}), people with 2+ calls {}: {:?}", seen.len(), on_road, repeats, how);
    println!("all out-of-town calls {out_calls} fees {fees:.0}; mutual aid {mutual}, unreachable {unreach}; minutes with every ambulance busy {busy_minutes}");
    println!("end: day {} people {} treasury {:.0}", w.clock.day(), w.citizens.len(), w.economy.treasury);
}
