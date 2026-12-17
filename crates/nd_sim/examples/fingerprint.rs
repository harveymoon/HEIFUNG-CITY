//! The refactor safety net: loads each city given, runs it on for some
//! game hours and prints `World::fingerprint` (a hash of the whole saved
//! state, its lines sorted) with the population, the treasury and the
//! tick times. Two builds that print the same fingerprint for the same
//! city simulated the same city: a step meant as a pure refactor must
//! match its baseline exactly.
//!
//! ```text
//! cargo run --profile fast -p nd_sim --example fingerprint -- [options] <city>...
//!   <city>          a save (.ron, gzip or plain; a real-place save finds its
//!                   `sites/` beside it), or `demo` / `demo:<seed>` (the demo
//!                   district, `scenarios::demo_district`)
//!   --hours N       game hours to run each city (default 24; 0 = as loaded)
//!   --omit a,b      also print a fingerprint without these fields (a field's
//!                   line and everything nested under it): for a commit that
//!                   deletes saved state, the baseline and the new build agree
//!                   on this one when nothing else changed. A dotted name
//!                   is the field inside the named ones only:
//!                   `traffic.cars.value.role` is the role of a vehicle on the
//!                   road, not a citizen's `role`
//!   --rules         the rule-based mind (default: the game's own mind, the
//!                   rules plus the mock spotlight backend)
//! ```
//!
//! One line per city:
//! `<city>: fingerprint <hash> (<bytes>) [omit <hash>] day <d> tick <t> pop <n> treasury <$> | load <s> s | tick mean <ms> p95 <ms> p99 <ms> max <ms>`

use nd_minds::{HybridMind, MockBackend, RuleBasedMind};
use nd_sim::{MindProvider, World, WorldConfig};
use std::time::Instant;

/// `World::fingerprint`'s hash over the RON's sorted lines, with the
/// lines of the `omit` fields (and their nested lines) left out.
fn fingerprint_without(ron: &str, omit: &[String]) -> u64 {
    let indent = |l: &str| l.len() - l.trim_start().len();
    let mut lines: Vec<&str> = Vec::new();
    let mut skip_to: Option<usize> = None;
    // The named fields a line is inside, outermost first.
    let mut inside: Vec<(usize, &str)> = Vec::new();
    for l in ron.lines() {
        if let Some(depth) = skip_to {
            // Nested lines of a skipped field, then its closing bracket at
            // the field's own depth.
            if indent(l) > depth {
                continue;
            }
            skip_to = None;
            let t = l.trim_start();
            if t.starts_with(']') || t.starts_with(')') || t.starts_with('}') {
                continue;
            }
        }
        let t = l.trim_start();
        let depth = indent(l);
        while inside.last().is_some_and(|&(d, _)| d >= depth) {
            inside.pop();
        }
        if let Some((name, rest)) = t.split_once(':') {
            let rest = rest.trim_end();
            let opens = rest.ends_with('[') || rest.ends_with('(') || rest.ends_with('{');
            let named = |o: &String| {
                let mut parts = o.rsplit('.');
                parts.next() == Some(name) && parts.zip(inside.iter().rev().map(|&(_, n)| Some(n)).chain(std::iter::repeat(None))).all(|(p, n)| Some(p) == n)
            };
            if omit.iter().any(named) {
                if opens {
                    skip_to = Some(depth);
                }
                continue;
            }
            if opens {
                inside.push((depth, name));
            }
        }
        lines.push(l);
    }
    lines.sort_unstable();
    let mut h: u64 = nd_sim::hash::FNV_OFFSET;
    for l in lines {
        for b in l.bytes().chain(std::iter::once(b'\n')) {
            h ^= b as u64;
            h = h.wrapping_mul(nd_sim::hash::FNV_PRIME);
        }
    }
    h
}

fn load(city: &str) -> World {
    if let Some(rest) = city.strip_prefix("demo") {
        let seed = rest.strip_prefix(':').and_then(|s| s.parse().ok()).unwrap_or(WorldConfig::default().seed);
        let mut w = World::new(WorldConfig { seed, ..WorldConfig::default() });
        w.drain_events();
        nd_sim::scenarios::demo_district(&mut w);
        return w;
    }
    World::read_save(city).unwrap_or_else(|e| panic!("{city}: {e}"))
}

fn main() {
    let mut hours: u64 = 24;
    let mut omit: Vec<String> = Vec::new();
    let mut rules = false;
    let mut cities: Vec<String> = Vec::new();
    let mut args = std::env::args().skip(1);
    while let Some(a) = args.next() {
        match a.as_str() {
            "--hours" => hours = args.next().and_then(|v| v.parse().ok()).expect("--hours N"),
            "--omit" => omit = args.next().expect("--omit a,b").split(',').filter(|s| !s.is_empty()).map(String::from).collect(),
            "--rules" => rules = true,
            _ => cities.push(a),
        }
    }
    if cities.is_empty() {
        eprintln!("usage: fingerprint [--hours N] [--omit a,b] [--rules] <save.ron | demo[:seed]>...");
        std::process::exit(2);
    }
    for city in &cities {
        let mut minds: Box<dyn MindProvider> = if rules { Box::new(RuleBasedMind::default()) } else { Box::new(HybridMind::new(Box::new(MockBackend::default()))) };
        let t = Instant::now();
        let mut w = load(city);
        let load_s = t.elapsed().as_secs_f64();
        let mut times: Vec<f64> = Vec::with_capacity((hours * 60) as usize);
        for _ in 0..hours * 60 {
            let t = Instant::now();
            w.tick(&mut *minds);
            times.push(t.elapsed().as_secs_f64() * 1000.0);
            w.drain_events();
        }
        let (h, len) = w.fingerprint().expect("fingerprint");
        let omitted = if omit.is_empty() { String::new() } else { format!(" omit {:016x}", fingerprint_without(&w.to_ron().expect("ron"), &omit)) };
        let ticks = if times.is_empty() {
            "no ticks".to_string()
        } else {
            let mean = times.iter().sum::<f64>() / times.len() as f64;
            let mut s = times.clone();
            s.sort_by(f64::total_cmp);
            format!("tick mean {mean:.2} ms p95 {:.1} p99 {:.1} max {:.1}", s[(s.len() - 1) * 95 / 100], s[(s.len() - 1) * 99 / 100], s[s.len() - 1])
        };
        println!(
            "{city}: fingerprint {h:016x} ({len}){omitted} day {} tick {} pop {} treasury {:.0} | load {load_s:.1} s | {ticks}",
            w.clock.day() + 1,
            w.clock.tick,
            w.citizens.len(),
            w.economy.treasury
        );
    }
}
