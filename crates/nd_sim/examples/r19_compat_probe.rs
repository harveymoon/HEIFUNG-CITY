//! [r19-compat] Old-save compatibility: loads one save the way the game
//! does (`World::read_save`: RON, then `after_load`), and holds its counts
//! against the same file read raw (the RON alone, before any load repair)
//! and against its `.meta.json` (what the game wrote beside it), then runs
//! one game hour (60 ticks, the game's own mind) and counts again. A panic
//! in the load or in a tick is caught and reported (the game's sim_fault).
//!
//! `r19_compat_probe <save.ron> [out.csv] [ticks]`
//!
//! Prints one line per stage and appends one CSV row to `out.csv` (header
//! written when the file is new). Run one save per process: an abort (stack
//! overflow, out of memory) then costs one row, not the sweep. Not part of
//! the game.
use nd_minds::{HybridMind, MockBackend};
use nd_sim::World;
use std::io::Write as _;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::time::Instant;

#[derive(Clone, Copy, Default)]
struct Counts {
    day: u64,
    pop: usize,
    buildings: usize,
    lots: usize,
    usable_lots: usize,
    roads: usize,
    road_km: f64,
    bridge_m: f32,
    cars: usize,
    treasury: f64,
}

fn counts(w: &World) -> Counts {
    Counts {
        day: w.clock.day(),
        pop: w.citizens.len(),
        buildings: w.buildings.len(),
        lots: w.lots.len(),
        usable_lots: w.lots.values().filter(|l| l.usable()).count(),
        roads: w.roads.segments.iter().filter(|s| s.alive).count(),
        road_km: w.roads.alive_segments().map(|(id, _)| { let (a, b) = w.roads.segment_points(id); a.distance(b) as f64 }).sum::<f64>() / 1000.0,
        bridge_m: w.bridges.spans.iter().map(|b| b.len()).sum(),
        cars: w.traffic.cars.len(),
        treasury: w.economy.treasury as f64,
    }
}

fn show(label: &str, c: &Counts) -> String {
    format!("{label}: day {} pop {} buildings {} lots {} (usable {}) roads {} ({:.2} km) bridges {:.0} m cars {} treasury {:.0}", c.day, c.pop, c.buildings, c.lots, c.usable_lots, c.roads, c.road_km, c.bridge_m, c.cars, c.treasury)
}

fn panic_text(e: Box<dyn std::any::Any + Send>) -> String {
    e.downcast_ref::<String>().cloned().or_else(|| e.downcast_ref::<&str>().map(|s| s.to_string())).unwrap_or_else(|| "panic".into())
}

fn meta_of(path: &str) -> Option<(u64, usize, Option<usize>, f64)> {
    let meta = path.strip_suffix(".ron")?.to_string() + ".meta.json";
    let text = std::fs::read_to_string(meta).ok()?;
    // Four numbers out of a small flat JSON object, without a JSON crate.
    let num = |key: &str| -> Option<f64> {
        let at = text.find(&format!("\"{key}\""))?;
        let rest = text[at..].split_once(':')?.1.trim_start();
        let end = rest.find(|c: char| !(c.is_ascii_digit() || c == '.' || c == '-' || c == 'e' || c == 'E' || c == '+')).unwrap_or(rest.len());
        rest[..end].parse().ok()
    };
    Some((num("day")? as u64, num("population")? as usize, num("buildings").map(|b| b as usize), num("treasury")?))
}

fn run(path: String, out: Option<String>, ticks: u64) {
    let name = std::path::Path::new(&path).file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
    let mut notes: Vec<String> = Vec::new();
    let meta = meta_of(&path);
    if let Some((day, pop, b, t)) = meta {
        println!("meta: day {day} pop {pop} buildings {b:?} treasury {t:.0}");
    }
    // The file read raw: the RON as written, no load repair.
    let t0 = Instant::now();
    let text = match std::fs::read(&path).map_err(|e| e.to_string()).and_then(|b| nd_sim::world::save_text(&b).map_err(|e| e.to_string())) {
        Ok(t) => t,
        Err(e) => {
            println!("READ FAILED: {e}");
            return;
        }
    };
    let read_s = t0.elapsed().as_secs_f64();
    let raw = match catch_unwind(AssertUnwindSafe(|| ron::from_str::<World>(&text))) {
        Ok(Ok(w)) => {
            let c = counts(&w);
            drop(w);
            Some(c)
        }
        Ok(Err(e)) => {
            notes.push(format!("raw parse error: {e}"));
            None
        }
        Err(e) => {
            notes.push(format!("raw parse panic: {}", panic_text(e)));
            None
        }
    };
    if let Some(c) = &raw {
        println!("{}", show("raw", c));
    }
    drop(text);
    // As the game loads it.
    let t1 = Instant::now();
    let loaded = catch_unwind(AssertUnwindSafe(|| World::read_save(&path)));
    let load_s = t1.elapsed().as_secs_f64();
    let mut world = match loaded {
        Ok(Ok(w)) => Some(w),
        Ok(Err(e)) => {
            notes.push(format!("LOAD ERROR: {e}"));
            None
        }
        Err(e) => {
            notes.push(format!("LOAD PANIC: {}", panic_text(e)));
            None
        }
    };
    let after_load = world.as_ref().map(counts);
    if let Some(c) = &after_load {
        println!("{} (load {load_s:.1}s, file read {read_s:.1}s)", show("loaded", c));
    }
    let mut after_hour = None;
    let mut fault = String::new();
    let mut run_s = 0.0;
    if let Some(w) = world.as_mut() {
        let mut minds = HybridMind::new(Box::new(MockBackend::default()));
        let t2 = Instant::now();
        for i in 0..ticks {
            if let Err(e) = catch_unwind(AssertUnwindSafe(|| w.tick(&mut minds))) {
                fault = format!("tick {} (+{i}): {}", w.clock.tick, panic_text(e));
                println!("SIM FAULT {fault}");
                break;
            }
        }
        run_s = t2.elapsed().as_secs_f64();
        if fault.is_empty() {
            let c = counts(w);
            println!("{} (run {run_s:.1}s)", show("+1h", &c));
            after_hour = Some(c);
        }
    }
    // Findings: a load that loses more than ~1% (and more than 4) of
    // buildings, lots or people, or whose treasury moves on load.
    let lost = |what: &str, before: usize, after: usize, notes: &mut Vec<String>| {
        if before > after && (before - after) as f64 > (before as f64 * 0.01).max(4.0) {
            notes.push(format!("{what} lost {} of {before}", before - after));
        }
    };
    if let (Some(r), Some(l)) = (&raw, &after_load) {
        lost("pop", r.pop, l.pop, &mut notes);
        lost("buildings", r.buildings, l.buildings, &mut notes);
        lost("usable lots", r.usable_lots, l.usable_lots, &mut notes);
        if l.road_km < r.road_km * 0.99 {
            notes.push(format!("road length {:.2} -> {:.2} km", r.road_km, l.road_km));
        }
        if (l.treasury - r.treasury).abs() > 1.0 + r.treasury.abs() * 0.001 {
            notes.push(format!("treasury {:.0} -> {:.0} on load", r.treasury, l.treasury));
        }
    }
    if let (Some(l), Some(h)) = (&after_load, &after_hour) {
        lost("pop in 1h", l.pop, h.pop, &mut notes);
        lost("buildings in 1h", l.buildings, h.buildings, &mut notes);
    }
    if let (Some((_, mpop, mb, _)), Some(r)) = (meta, &raw) {
        if mpop != r.pop || mb.is_some_and(|b| b != r.buildings) {
            notes.push(format!("meta pop {mpop} buildings {mb:?} vs file {} {}", r.pop, r.buildings));
        }
    }
    if !fault.is_empty() {
        notes.push(format!("SIM FAULT {fault}"));
    }
    let ok = after_load.is_some();
    println!("RESULT {name}: load {} notes: {}", if ok { "ok" } else { "FAILED" }, if notes.is_empty() { "-".into() } else { notes.join("; ") });
    if let Some(out) = out {
        let new = !std::path::Path::new(&out).exists();
        let mut f = std::fs::OpenOptions::new().create(true).append(true).open(&out).expect("csv");
        if new {
            writeln!(f, "save,day,load_ok,load_s,run_s,pop_raw,pop_load,pop_1h,bld_raw,bld_load,bld_1h,lots_raw,lots_load,lots_1h,usable_raw,usable_load,usable_1h,roads_raw,roads_load,road_km_raw,road_km_load,cars_load,cars_1h,treasury_raw,treasury_load,treasury_1h,notes").unwrap();
        }
        let g = |c: &Option<Counts>, f: fn(&Counts) -> String| c.as_ref().map(f).unwrap_or_default();
        let day = raw.or(after_load).map(|c| c.day + 1).unwrap_or(0);
        writeln!(
            f,
            "{path},{day},{ok},{load_s:.1},{run_s:.1},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},\"{}\"",
            g(&raw, |c| c.pop.to_string()),
            g(&after_load, |c| c.pop.to_string()),
            g(&after_hour, |c| c.pop.to_string()),
            g(&raw, |c| c.buildings.to_string()),
            g(&after_load, |c| c.buildings.to_string()),
            g(&after_hour, |c| c.buildings.to_string()),
            g(&raw, |c| c.lots.to_string()),
            g(&after_load, |c| c.lots.to_string()),
            g(&after_hour, |c| c.lots.to_string()),
            g(&raw, |c| c.usable_lots.to_string()),
            g(&after_load, |c| c.usable_lots.to_string()),
            g(&after_hour, |c| c.usable_lots.to_string()),
            g(&raw, |c| c.roads.to_string()),
            g(&after_load, |c| c.roads.to_string()),
            g(&raw, |c| format!("{:.2}", c.road_km)),
            g(&after_load, |c| format!("{:.2}", c.road_km)),
            g(&after_load, |c| c.cars.to_string()),
            g(&after_hour, |c| c.cars.to_string()),
            g(&raw, |c| format!("{:.0}", c.treasury)),
            g(&after_load, |c| format!("{:.0}", c.treasury)),
            g(&after_hour, |c| format!("{:.0}", c.treasury)),
            notes.join("; ").replace('"', "'"),
        )
        .unwrap();
    }
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let path = args.get(1).cloned().expect("r19_compat_probe <save.ron> [out.csv] [ticks]");
    let out = args.get(2).cloned();
    let ticks: u64 = args.get(3).and_then(|s| s.parse().ok()).unwrap_or(60);
    // Quiet the default hook's backtrace noise; the panic text is reported.
    std::panic::set_hook(Box::new(|info| eprintln!("panic: {info}")));
    // A big stack, as the game's sim thread has (deep RON nests).
    std::thread::Builder::new().stack_size(256 << 20).spawn(move || run(path, out, ticks)).unwrap().join().unwrap();
}
