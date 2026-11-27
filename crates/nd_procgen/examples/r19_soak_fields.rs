//! [r19-soak] Where a saved city's memory is: the `{:#?}` text of the
//! `World` split by field path to `ND_DEPTH` levels (default 2, e.g.
//! `economy.history`), biggest first, and the paths that hold NaN / inf
//! (with a sample line). Optionally runs `ticks` first.
//!
//! `r19_soak_fields <save.ron> [ticks]`. Not part of the game.
use nd_minds::{HybridMind, MockBackend};
use nd_sim::World;
use std::collections::BTreeMap;
use std::fmt::Write as _;

struct Sizer {
    depth: usize,
    path: Vec<String>,
    sizes: BTreeMap<String, u64>,
    nan: BTreeMap<String, (u32, String)>,
    line: String,
}

impl Sizer {
    fn end_line(&mut self) {
        let line = std::mem::take(&mut self.line);
        let indent = line.len() - line.trim_start_matches(' ').len();
        let level = indent / 4;
        let t = line.trim_start();
        // A "name: value" line names the path at its level.
        if let Some((name, _)) = t.split_once(": ") {
            if name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') && level >= 1 {
                self.path.truncate(level - 1);
                self.path.push(name.to_string());
            }
        } else if level >= 1 && self.path.len() > level {
            self.path.truncate(level);
        }
        let key = self.path.iter().take(self.depth).cloned().collect::<Vec<_>>().join(".");
        *self.sizes.entry(key.clone()).or_default() += line.len() as u64 + 1;
        let bad = t.contains("NaN") || t.split(|c: char| !(c.is_ascii_alphanumeric() || c == '-')).any(|w| w == "inf" || w == "-inf");
        if bad {
            let full = self.path.join(".");
            let e = self.nan.entry(full).or_insert((0, t.chars().take(120).collect()));
            e.0 += 1;
        }
    }
}

impl std::fmt::Write for Sizer {
    fn write_str(&mut self, s: &str) -> std::fmt::Result {
        for ch in s.chars() {
            if ch == '\n' {
                self.end_line();
            } else {
                self.line.push(ch);
            }
        }
        Ok(())
    }
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let mut w = World::read_save(&args[1]).expect("load");
    let ticks: u64 = args.get(2).and_then(|s| s.parse().ok()).unwrap_or(0);
    let mut minds = HybridMind::new(Box::new(MockBackend::default()));
    for _ in 0..ticks {
        w.tick(&mut minds);
        w.drain_events();
    }
    let depth: usize = std::env::var("ND_DEPTH").ok().and_then(|s| s.parse().ok()).unwrap_or(2);
    let mut s = Sizer { depth, path: Vec::new(), sizes: BTreeMap::new(), nan: BTreeMap::new(), line: String::new() };
    let _ = write!(s, "{w:#?}\n");
    println!("day {} {} pop {}", w.clock.day() + 1, w.clock.format_hhmm(), w.citizens.len());
    let mut v: Vec<_> = s.sizes.iter().collect();
    v.sort_by_key(|(_, b)| std::cmp::Reverse(**b));
    let filter = std::env::var("ND_FILTER").unwrap_or_default();
    for (k, b) in v.iter().filter(|(k, _)| k.starts_with(&filter)).take(60) {
        println!("{:10.2} MB  {k}", **b as f64 / 1e6);
    }
    println!("NaN / inf by path:");
    for (k, (n, sample)) in s.nan.iter().filter(|(k, _)| !k.starts_with("connectivity.access")).take(40) {
        println!("  {n:6}  {k}   e.g. {sample}");
    }
}
