//! [r37-people] Before/after counts for the people-and-services lane:
//! loads each save, runs it on for `--hours` game hours (default 24) and
//! prints the fingerprint, population, treasury, tick times and the
//! counts the lane's items touch: crimes by kind (offences and police
//! crime calls), crashes, arrests, couples, births, students, campus
//! students with jobs, partner ties.
//!
//! ```text
//! cargo run --profile fast -p nd_sim --features probes --example r37_people_probe -- [--hours N] <save.ron>...
//! ```

use nd_minds::{HybridMind, MockBackend};
use nd_sim::services::IncidentKind;
use nd_sim::{MindProvider, World};
use std::collections::BTreeMap;
use std::time::Instant;

fn main() {
    let mut hours: u64 = 24;
    let mut cities: Vec<String> = Vec::new();
    let mut args = std::env::args().skip(1);
    while let Some(a) = args.next() {
        match a.as_str() {
            "--hours" => hours = args.next().and_then(|v| v.parse().ok()).expect("--hours N"),
            _ => cities.push(a),
        }
    }
    for city in &cities {
        let mut minds: Box<dyn MindProvider> = Box::new(HybridMind::new(Box::new(MockBackend::default())));
        let mut w = World::read_save(city).unwrap_or_else(|e| panic!("{city}: {e}"));
        let off0 = w.society.crime.stats.offences_total;
        let arrests0 = w.society.crime.stats.arrests_total;
        let life0 = w.society.life.total;
        let pop0 = w.citizens.len();
        let treas0 = w.economy.treasury;
        let mut last_id = w.services.incidents.iter().map(|i| i.id).max().unwrap_or(0);
        let mut calls: BTreeMap<String, u32> = BTreeMap::new();
        let mut times: Vec<f64> = Vec::with_capacity((hours * 60) as usize);
        for _ in 0..hours * 60 {
            let t = Instant::now();
            w.tick(&mut *minds);
            times.push(t.elapsed().as_secs_f64() * 1000.0);
            w.drain_events();
            for i in w.services.incidents.iter().filter(|i| i.id > last_id) {
                let k = match (i.kind, i.crime) {
                    (IncidentKind::Crime, Some(c)) => format!("crime:{}", c.label()),
                    (k, _) => k.label().to_string(),
                };
                *calls.entry(k).or_default() += 1;
            }
            last_id = w.services.incidents.iter().map(|i| i.id).max().unwrap_or(last_id).max(last_id);
        }
        // The day's life events: today's (since midnight) plus what rolled into the total.
        let life = w.society.life.total;
        let off = w.society.crime.stats.offences_total;
        let kinds = ["theft", "burglary", "assault", "murder", "vandalism"];
        let offences: Vec<String> = (0..5).map(|k| format!("{} {}", kinds[k], off[k] - off0[k] + 0)).collect();
        let studying = w.citizens.values().filter(|c| c.studies_until > 0 && c.age < c.studies_until).count();
        let studying_working = w.citizens.values().filter(|c| c.studies_until > 0 && c.age < c.studies_until && c.work.is_some()).count();
        let enrolled: Vec<_> = w.corps.campuses.iter().flat_map(|k| k.students.iter().copied()).collect();
        let enrolled_working = enrolled.iter().filter(|c| w.citizens.get(**c).is_some_and(|c| c.work.is_some())).count();
        let partners = w.social.circles.values().map(|c| c.ties.iter().filter(|t| t.partner).count()).sum::<usize>() / 2;
        let couples_hh = w
            .households
            .values()
            .filter(|h| h.members.iter().filter(|m| w.citizens.get(**m).is_some_and(|c| c.age >= 18)).count() >= 2)
            .count();
        let mean = times.iter().sum::<f64>() / times.len().max(1) as f64;
        let mut s = times.clone();
        s.sort_by(f64::total_cmp);
        let (p95, max) = if s.is_empty() { (0.0, 0.0) } else { (s[(s.len() - 1) * 95 / 100], s[s.len() - 1]) };
        let (h, _) = w.fingerprint().expect("fingerprint");
        println!("{city}: fingerprint {h:016x} | pop {pop0} -> {} | treasury {treas0:.0} -> {:.0} | tick mean {mean:.2} ms p95 {p95:.1} max {max:.1}", w.citizens.len(), w.economy.treasury);
        println!("  offences: {} | arrests {} | offenders now {}", offences.join(", "), w.society.crime.stats.arrests_total - arrests0, w.society.crime.offenders.len());
        println!("  calls: {}", calls.iter().map(|(k, v)| format!("{k} {v}")).collect::<Vec<_>>().join(", "));
        println!(
            "  life (rolled at midnight): couples {} births {} came_of_age {} graduated {} moved_out {} | adult-pair households {couples_hh} partner ties {partners}",
            life.couples - life0.couples,
            life.births - life0.births,
            life.came_of_age - life0.came_of_age,
            life.graduated - life0.graduated,
            life.moved_out - life0.moved_out,
        );
        println!("  students: studying {studying} (with jobs {studying_working}) | enrolled on campus {} (with jobs {enrolled_working})", enrolled.len());
    }
}
