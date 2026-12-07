//! [r30-merge] What a load (and one game day after it) makes of a saved
//! city, dumped for comparing two builds: every parcel (key, outline hash,
//! area, usable), every ParcelZone key of the plan and whether it finds its
//! parcel, every lot and building, and a summary line (parcels, usable m2,
//! lots, buildings, population, treasury). Run on main and on a branch,
//! then compare the dumps (lost or changed parcels, zoning, buildings).
//! `cargo run --profile fast -p nd_sim --features probes --example r30_merge_probe -- <out_dir> <save.ron>...`
use nd_minds::RuleBasedMind;
use nd_sim::World;
use std::fmt::Write as _;
use std::time::Instant;

fn h(pts: &[glam::Vec2]) -> u64 {
    let mut x: u64 = 0xcbf29ce484222325;
    for p in pts {
        for v in [p.x, p.y] {
            for b in ((v * 100.0).round() as i64).to_le_bytes() {
                x ^= b as u64;
                x = x.wrapping_mul(0x100000001b3);
            }
        }
    }
    x
}

fn dump(w: &World, stage: &str, name: &str, out: &str) {
    let mut s = String::new();
    let mut usable_m2 = 0.0f64;
    let mut usable_n = 0usize;
    for p in &w.parcels.parcels {
        let usable = p.path_frontage && !p.rough && !p.under_deck;
        if usable {
            usable_m2 += p.area as f64;
            usable_n += 1;
        }
        let k = p.key;
        let _ = writeln!(s, "P {},{},{},{},{},{} {:016x} {:.1} {}", k.center.0, k.center.1, k.front[0].0, k.front[0].1, k.front[1].0, k.front[1].1, h(&p.polygon), p.area, usable as u8);
    }
    let mut zones = (0usize, 0usize);
    for (gid, g) in w.master.gestures.iter() {
        if let nd_sim::plan::Gesture::ParcelZone { parcels, land_use, .. } = g {
            for k in parcels {
                let found = w.parcels.find(k).is_some();
                zones.0 += 1;
                zones.1 += found as usize;
                let _ = writeln!(s, "Z {} {},{},{},{},{},{} {:?} {}", gid.0, k.center.0, k.center.1, k.front[0].0, k.front[0].1, k.front[1].0, k.front[1].1, land_use, found as u8);
            }
        }
    }
    for (id, l) in w.lots.iter() {
        let _ = writeln!(s, "L {:?} {:.0},{:.0} {:016x} {:?}", id, l.center.x, l.center.y, h(&l.polygon), l.building);
    }
    for (id, b) in w.buildings.iter() {
        let _ = writeln!(s, "B {:?} {:?} {}", id, b.lot, b.name);
    }
    let summary = format!(
        "{name} {stage}: parcels {} usable {} ({:.0} m2) zone keys {} found {} lots {} buildings {} population {} treasury {:.0}",
        w.parcels.parcels.len(),
        usable_n,
        usable_m2,
        zones.0,
        zones.1,
        w.lots.len(),
        w.buildings.len(),
        w.citizens.len(),
        w.economy.treasury
    );
    println!("{summary}");
    let _ = writeln!(s, "S {summary}");
    std::fs::write(format!("{out}/{name}.{stage}.txt"), s).expect("write dump");
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let out = &args[1];
    std::fs::create_dir_all(out).expect("out dir");
    for path in &args[2..] {
        let name = std::path::Path::new(path).file_stem().unwrap().to_string_lossy().to_string();
        let t = Instant::now();
        let mut w = World::read_save(path).unwrap_or_else(|e| panic!("{path}: {e}"));
        println!("== {path}: load {:.1} s; migrations {:?}; relay {:?}", t.elapsed().as_secs_f64(), w.load_report.as_ref().map(|r| r.migrations.clone()), w.load_report.as_ref().and_then(|r| r.relay.as_ref().map(|x| x.line())));
        if let Some(r) = w.load_report.as_ref().and_then(|r| r.relay.as_ref()) {
            for (id, n, at) in &r.demolished {
                println!("  demolished on load: {id:?} {n} at ({:.0},{:.0})", at.x, at.y);
            }
        }
        dump(&w, "load", &name, out);
        if std::env::var_os("PROBE_NO_DAY").is_some() {
            continue;
        }
        let mut m = RuleBasedMind::default();
        let t = Instant::now();
        for _ in 0..nd_sim::clock::MINUTES_PER_DAY {
            w.tick(&mut m);
        }
        println!("  one day {:.0} s", t.elapsed().as_secs_f64());
        dump(&w, "day", &name, out);
    }
}
