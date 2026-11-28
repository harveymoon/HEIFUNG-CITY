//! [r19-soak] Long stability ("soak") run: a saved city or a freshly
//! generated one, run for days with the game's own mind, logging every
//! in-game hour what could degrade with time: population, treasury,
//! vehicles standing still for more than 2 h, people without a home or
//! food, the tick time (mean and worst of the hour), the process memory and
//! the big collections. Every `ND_FIELDS_EVERY` hours (default 6) it also
//! sizes every field of the `World` by its `{:#?}` text (private caches
//! too) and counts NaN / inf in it, to catch a list that is never pruned.
//!
//! `r19_soak_probe save <save.ron> <days> <out_dir>`
//! `r19_soak_probe gen <city preset> <landscape preset> <seed> <days> <out_dir>`
//!
//! Writes `<out_dir>/hours.csv`, `<out_dir>/fields.csv` and the city at the
//! end (`<out_dir>/end.ron`). A panic in a tick is logged (as the game's
//! sim_fault) and the run stops. Not part of the game.
use nd_minds::{HybridMind, MockBackend};
use nd_procgen::citygen::{self, CityPreset};
use nd_sim::traffic::CarId;
use nd_sim::{LandscapeParams, World, WorldConfig};
use std::collections::{BTreeMap, HashMap};
use std::fmt::Write as _;
use std::io::Write as _;
use std::time::Instant;

#[cfg(windows)]
fn process_memory_mb() -> (f64, f64, f64) {
    #[repr(C)]
    #[derive(Default)]
    struct Counters {
        cb: u32,
        page_faults: u32,
        peak_working_set: usize,
        working_set: usize,
        quota_peak_paged: usize,
        quota_paged: usize,
        quota_peak_non_paged: usize,
        quota_non_paged: usize,
        pagefile: usize,
        peak_pagefile: usize,
    }
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetCurrentProcess() -> isize;
        fn K32GetProcessMemoryInfo(process: isize, counters: *mut Counters, cb: u32) -> i32;
    }
    let mut c = Counters { cb: std::mem::size_of::<Counters>() as u32, ..Default::default() };
    // SAFETY: a pseudo-handle for this process and a buffer of the size we say.
    let ok = unsafe { K32GetProcessMemoryInfo(GetCurrentProcess(), &mut c, c.cb) };
    if ok == 0 {
        return (0.0, 0.0, 0.0);
    }
    let mb = |n: usize| n as f64 / 1_048_576.0;
    (mb(c.working_set), mb(c.peak_working_set), mb(c.pagefile))
}

#[cfg(not(windows))]
fn process_memory_mb() -> (f64, f64, f64) {
    (0.0, 0.0, 0.0)
}

/// Splits the pretty `{:#?}` text of the world by top-level field (a line
/// indented by exactly four spaces starts one) and counts its bytes and the
/// NaN / inf it holds, without keeping the text.
#[derive(Default)]
struct FieldSizer {
    sizes: BTreeMap<String, (u64, u32)>,
    current: String,
    at_line_start: bool,
    spaces: u32,
    capturing: Option<String>,
    tail: String,
}

impl std::fmt::Write for FieldSizer {
    fn write_str(&mut self, s: &str) -> std::fmt::Result {
        for ch in s.chars() {
            if ch == '\n' {
                self.at_line_start = true;
                self.spaces = 0;
                self.capturing = None;
            } else if self.at_line_start {
                if ch == ' ' {
                    self.spaces += 1;
                } else {
                    self.at_line_start = false;
                    if self.spaces == 4 {
                        self.capturing = Some(String::new());
                    }
                }
            }
            if let Some(name) = self.capturing.as_mut() {
                if ch == ':' {
                    self.current = std::mem::take(name);
                    self.capturing = None;
                } else if ch.is_ascii_alphanumeric() || ch == '_' {
                    name.push(ch);
                } else if ch != ' ' {
                    self.capturing = None;
                }
            }
            let e = self.sizes.entry(self.current.clone()).or_default();
            e.0 += ch.len_utf8() as u64;
            // NaN / inf as a value (not inside a name like "info").
            self.tail.push(ch);
            if self.tail.len() > 6 {
                self.tail.remove(0);
            }
            if self.tail.ends_with("NaN") || ((self.tail.ends_with("inf,") || self.tail.ends_with("inf\n")) && !self.tail.as_bytes()[..self.tail.len().saturating_sub(4)].last().is_some_and(|b| b.is_ascii_alphanumeric() || *b == b'_' || *b == b'"')) {
                e.1 += 1;
            }
        }
        Ok(())
    }
}

fn field_sizes(w: &World) -> BTreeMap<String, (u64, u32)> {
    let mut s = FieldSizer { at_line_start: false, ..Default::default() };
    let _ = write!(s, "{w:#?}");
    s.sizes
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let mode = args.get(1).map_or("save", |s| s.as_str());
    let (mut w, days, out) = match mode {
        "gen" => {
            let preset = CityPreset::parse(&args[2]).expect("city preset");
            let land = match args[3].as_str() {
                "coast" => nd_sim::landscape::LandscapePreset::Coast,
                "delta" => nd_sim::landscape::LandscapePreset::Delta,
                "river" | "river_valley" => nd_sim::landscape::LandscapePreset::RiverValley,
                "plains" => nd_sim::landscape::LandscapePreset::Plains,
                "flat" => nd_sim::landscape::LandscapePreset::Flat,
                _ => nd_sim::landscape::LandscapePreset::Islands,
            };
            let seed: u64 = args[4].parse().expect("seed");
            // As the game's `generate_city`: a new game (highway on, 60k)
            // with the example city laid on it.
            let mut params = LandscapeParams::preset(land, seed);
            params.highway = true;
            let mut w = World::new(WorldConfig { landscape: params, ..WorldConfig::default() });
            w.economy.treasury = 60_000.0;
            w.economy.ledger = Default::default();
            w.drain_events();
            let plan = citygen::generate(preset, seed, &w.landscape);
            let laid = citygen::lay_city(&mut w, &plan);
            w.drain_events();
            println!("{preset:?} on {land:?} seed {seed}: {} lots", laid.lots);
            (w, args[5].parse::<u64>().expect("days"), args[6].clone())
        }
        _ => {
            let w = World::read_save(&args[2]).expect("load");
            (w, args[3].parse::<u64>().expect("days"), args[4].clone())
        }
    };
    std::fs::create_dir_all(&out).unwrap();
    let fields_every: u64 = std::env::var("ND_FIELDS_EVERY").ok().and_then(|s| s.parse().ok()).unwrap_or(6);
    let mut minds = HybridMind::new(Box::new(MockBackend::default()));
    // [r19-jams2] PERTURB=k: the first k ticks with the idle mind (as
    // `r19_jams_probe`), to see whether a run's fate depends on small nudges.
    let perturb: u64 = std::env::var("PERTURB").ok().and_then(|s| s.parse().ok()).unwrap_or(0);
    for _ in 0..perturb {
        w.tick(&mut nd_sim::mind::IdleMind);
        w.drain_events();
    }
    let start = w.clock.tick;
    let end = start + days * 1440;
    println!("start: day {} {} tick {start} pop {} treasury {:.0} buildings {} cars {}", w.clock.day() + 1, w.clock.format_hhmm(), w.citizens.len(), w.economy.treasury, w.buildings.len(), w.traffic.cars.len());
    let mut hours = std::fs::File::create(format!("{out}/hours.csv")).unwrap();
    writeln!(hours, "day,hour,tick,pop,households,buildings,treasury,cars,stuck2h,stuck6h,unhoused,homeless,hungry,tick_mean_ms,tick_max_ms,ws_mb,peak_ws_mb,commit_mb,ships,boats_n,freight_queue,inbound_unanswered,cleanups,airlifts,events,nan_citizens,nan_cars,nan_households,neg_households,wall_s,dem0,dem1,dem2,dem3,dem4,dem5,unemployed,homes_free,jobs_free,waiting_imm,emigrated_total,businesses,closed_total,deals_today,sites,bus_riders_today,bus_waiting,tax_today,rent_stressed,ooc_calls,ooc_fees,mutual_aid,unreachable,waiting_amb,in_hospital,ambulances,queued_med,unanswered").unwrap();
    // [r19-audit] the ledger of every day (rows and itemised lines), written at 01:00.
    let mut daily = std::fs::File::create(format!("{out}/daily.csv")).unwrap();
    writeln!(daily, "day,flow,item,amount,count").unwrap();
    let mut fields = std::fs::File::create(format!("{out}/fields.csv")).unwrap();
    writeln!(fields, "day,hour,field,bytes,nan_inf").unwrap();
    let mut still: HashMap<CarId, (nd_sim::Vec2, u64)> = HashMap::new();
    let (mut sum_ms, mut max_ms, mut n_ticks) = (0.0f64, 0.0f64, 0u32);
    let (mut worst_ms, mut worst_at) = (0.0f64, 0u64);
    let t0 = Instant::now();
    let dump_fields = |w: &World, fields: &mut std::fs::File| {
        let t = Instant::now();
        let sizes = field_sizes(w);
        for (k, (b, n)) in &sizes {
            writeln!(fields, "{},{},{},{},{}", w.clock.day() + 1, w.clock.hour(), k, b, n).unwrap();
        }
        let total: u64 = sizes.values().map(|x| x.0).sum();
        let nan: u32 = sizes.values().map(|x| x.1).sum();
        let mut top: Vec<_> = sizes.iter().collect();
        top.sort_by_key(|(_, (b, _))| std::cmp::Reverse(*b));
        println!(
            "  fields: {:.1} MB debug text, {nan} NaN/inf ({}), {:.1}s; top {}",
            total as f64 / 1e6,
            sizes.iter().filter(|(_, x)| x.1 > 0).map(|(k, x)| format!("{k}:{}", x.1)).collect::<Vec<_>>().join(" "),
            t.elapsed().as_secs_f32(),
            top.iter().take(8).map(|(k, (b, _))| format!("{k} {:.1}MB", *b as f64 / 1e6)).collect::<Vec<_>>().join(", ")
        );
    };
    dump_fields(&w, &mut fields);
    while w.clock.tick < end {
        let from = w.clock.tick;
        let tt = Instant::now();
        let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| w.tick(&mut minds)));
        let ms = tt.elapsed().as_secs_f64() * 1000.0;
        if r.is_err() {
            println!("SIM_FAULT: panic in the tick from {from} (day {} {})", w.clock.day() + 1, w.clock.format_hhmm());
            break;
        }
        w.drain_events();
        sum_ms += ms;
        n_ticks += 1;
        if ms > max_ms {
            max_ms = ms;
        }
        if ms > worst_ms {
            worst_ms = ms;
            worst_at = from;
        }
        let tick = w.clock.tick;
        for (id, c) in w.traffic.cars.iter() {
            let e = still.entry(id).or_insert((c.pos, tick));
            if c.pos.distance(e.0) > 1.0 {
                *e = (c.pos, tick);
            }
        }
        if tick % 60 == 0 {
            still.retain(|id, _| w.traffic.cars.contains_key(*id));
            let bad_cit = w.citizens.values().filter(|c| !c.pos.is_finite() || !c.savings.is_finite()).count();
            let bad_car = w.traffic.cars.values().filter(|c| !c.pos.is_finite() || !c.v.is_finite() || !c.s.is_finite()).count();
            let bad_hh = w.households.values().filter(|h| !h.money.is_finite()).count();
            let neg_hh = w.households.values().filter(|h| h.money < 0.0).count();
            let stuck2h = still.values().filter(|(_, t)| tick - t >= 120).count();
            let stuck6h = still.values().filter(|(_, t)| tick - t >= 360).count();
            let (ws, peak, commit) = process_memory_mb();
            let e = &w.economy;
            let mean = sum_ms / n_ticks.max(1) as f64;
            write!(
                hours,
                "{},{},{},{},{},{},{:.0},{},{},{},{},{},{},{:.2},{:.1},{:.0},{:.0},{:.0},{},{},{},{},{},{},{},{},{},{},{},{:.0}",
                w.clock.day() + 1,
                w.clock.hour(),
                tick,
                w.citizens.len(),
                w.households.len(),
                w.buildings.len(),
                e.treasury,
                w.traffic.cars.len(),
                stuck2h,
                stuck6h,
                e.unhoused,
                w.homeless_people(),
                e.market.hungry,
                mean,
                max_ms,
                ws,
                peak,
                commit,
                w.ports.ships.len(),
                w.boats.boats.len(),
                w.freight_queue.len(),
                w.inbound_unanswered.len(),
                w.cleanups.len(),
                w.airlifts.len(),
                w.events.len(),
                bad_cit,
                bad_car,
                bad_hh,
                neg_hh,
                t0.elapsed().as_secs_f64()
            )
            .unwrap();
            write!(
                hours,
                ",{:.3},{:.3},{:.3},{:.3},{:.3},{:.3},{},{},{},{},{},{},{},{},{},{},{},{:.0},{}",
                e.demand[0], e.demand[1], e.demand[2], e.demand[3], e.demand[4], e.demand[5],
                e.unemployed, e.homes_free, e.jobs_free, e.waiting_immigrants, e.emigrated_total,
                e.market.businesses, e.market.closed_total, e.market.deals_today, e.sites,
                e.transit.riders_today, e.transit.waiting, e.tax_today, e.rent_stressed_households
            )
            .unwrap();
            let st = &w.services.stats;
            writeln!(
                hours,
                ",{},{:.0},{},{},{},{},{},{},{}",
                st.out_of_town_calls_today, st.out_of_town_fees_today, st.mutual_aid_today, st.unreachable_today,
                st.waiting_for_ambulance, st.in_hospital,
                w.services.units.values().filter(|u| u.kind == nd_sim::services::UnitKind::Ambulance).count(),
                st.queued[2], st.unanswered_today
            )
            .unwrap();
            if tick % 1440 == 60 {
                let d = w.clock.day(); // the day just ended is `d` (1-based)
                for (i, f) in nd_sim::economy::Flow::ALL.iter().enumerate() {
                    let a = e.ledger.yesterday[i];
                    if a != 0.0 {
                        writeln!(daily, "{d},{f:?},ROW,{a:.0},").unwrap();
                    }
                }
                for it in &e.ledger.items_yesterday {
                    let name = format!("{:?}", it.item).replace(',', ";");
                    writeln!(daily, "{d},{:?},{name},{:.0},{}", it.flow, it.amount, it.count).unwrap();
                }
                daily.flush().unwrap();
            }
            hours.flush().unwrap();
            if w.clock.hour() % 6 == 0 {
                println!(
                    "day {} {:02}:00 pop {} treasury {:.0} cars {} stuck>2h {} >6h {} unhoused {} homeless {} hungry {} tick {:.1}/{:.0} ms ws {:.0} MB | nan {} {} {} | {:.0}s",
                    w.clock.day() + 1,
                    w.clock.hour(),
                    w.citizens.len(),
                    e.treasury,
                    w.traffic.cars.len(),
                    stuck2h,
                    stuck6h,
                    e.unhoused,
                    w.homeless_people(),
                    e.market.hungry,
                    mean,
                    max_ms,
                    ws,
                    bad_cit,
                    bad_car,
                    bad_hh,
                    t0.elapsed().as_secs_f32()
                );
            }
            if !e.treasury.is_finite() {
                println!("TREASURY NOT FINITE");
            }
            sum_ms = 0.0;
            max_ms = 0.0;
            n_ticks = 0;
            if fields_every > 0 && (tick - start) % (fields_every * 60) == 0 {
                dump_fields(&w, &mut fields);
            }
        }
    }
    let c = nd_sim::SimClock { tick: worst_at };
    println!("worst tick {:.0} ms at day {} {}", worst_ms, c.day() + 1, c.format_hhmm());
    println!("end: day {} {} pop {} treasury {:.0} buildings {} cars {} | {:.0}s", w.clock.day() + 1, w.clock.format_hhmm(), w.citizens.len(), w.economy.treasury, w.buildings.len(), w.traffic.cars.len(), t0.elapsed().as_secs_f32());
    let tick = w.clock.tick;
    let mut rows: Vec<_> = still.iter().filter(|(_, (_, t))| tick - t >= 360).collect();
    rows.sort_by_key(|(_, (_, t))| *t);
    for (id, (p, t)) in rows.iter().take(15) {
        let car = &w.traffic.cars[**id];
        println!("  standing {} h at ({:.0},{:.0}): cargo {:?} bus {} parked-ish v {:.1}", (tick - t) / 60, p.x, p.y, car.cargo.as_ref().map(|_| "yes"), car.bus.is_some(), car.v);
    }
    std::fs::write(format!("{out}/end.ron"), w.to_ron().unwrap()).unwrap();
    println!("saved {out}/end.ron");
}
