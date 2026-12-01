//! [r25-site2] One start square of a real site, guarded: start a city on
//! the site, lay the demo district, run game days, save and load. The run
//! stops with a message (and a backtrace of where it was allocating) when
//! it uses more memory or time than allowed, so a sweep over many squares
//! can never hang the machine. Not part of the game.
//!
//! `real_site_sweep <site.hfsite> <days> <east,north> [scale]` runs one square;
//! `real_site_sweep <site.hfsite> list [n]` prints the default centre and an
//! n x n grid (default 5) of start squares that pass the New Game checks.
//! Limits: `ND_CAP_MB` (default 6000), `ND_CAP_S` (default 900).

use nd_minds::RuleBasedMind;
use nd_sim::landscape::{site_info, Landscape, SiteStart};
use nd_sim::{Vec2, World, WorldConfig};
use std::alloc::{GlobalAlloc, Layout, System};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::time::Instant;

struct Capped;
static USED: AtomicUsize = AtomicUsize::new(0);
static PEAK: AtomicUsize = AtomicUsize::new(0);
static CAP: AtomicUsize = AtomicUsize::new(usize::MAX);
static TRIPPED: AtomicBool = AtomicBool::new(false);
static STAGE: std::sync::Mutex<&'static str> = std::sync::Mutex::new("start");

unsafe impl GlobalAlloc for Capped {
    unsafe fn alloc(&self, l: Layout) -> *mut u8 {
        let now = USED.fetch_add(l.size(), Ordering::Relaxed) + l.size();
        PEAK.fetch_max(now, Ordering::Relaxed);
        if now > CAP.load(Ordering::Relaxed) && !TRIPPED.swap(true, Ordering::SeqCst) {
            // Over the limit: say where, then stop the process.
            CAP.store(usize::MAX, Ordering::Relaxed);
            let stage = STAGE.try_lock().map(|s| *s).unwrap_or("?");
            println!("RESULT memory: over the limit ({} MB) in stage '{stage}'", now / 1_000_000);
            eprintln!("{}", std::backtrace::Backtrace::force_capture());
            std::process::exit(3);
        }
        unsafe { System.alloc(l) }
    }
    unsafe fn dealloc(&self, p: *mut u8, l: Layout) {
        USED.fetch_sub(l.size(), Ordering::Relaxed);
        unsafe { System.dealloc(p, l) }
    }
}

#[global_allocator]
static A: Capped = Capped;

fn stage(s: &'static str) {
    *STAGE.lock().unwrap() = s;
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let bytes = std::fs::read(&args[1]).expect("site file");
    if args.get(2).map(String::as_str) == Some("list") {
        let n: i32 = args.get(3).and_then(|s| s.parse().ok()).unwrap_or(5);
        let site = wi_site::Site::from_bytes(&bytes).expect("site");
        let size = (site.height.spec.nx - 1) as f32 * 10.0;
        let room = size * 0.5 - 1800.0;
        let mut seen = std::collections::BTreeSet::new();
        let mut out = vec![[0.0f32, 0.0]];
        if let Some(b) = site_info::best_start(&site, [0.0, 0.0]) {
            out.push(b);
        }
        for j in 0..n {
            for i in 0..n {
                let f = |k: i32| if n > 1 { -room + 2.0 * room * k as f32 / (n - 1) as f32 } else { 0.0 };
                out.push(site_info::snap_offset(&site, [f(i), f(j)]));
            }
        }
        for o in out {
            let c = site_info::start_checks(&site, o);
            if c.ok() && seen.insert((c.offset[0] as i32, c.offset[1] as i32)) {
                println!("{},{}", c.offset[0], c.offset[1]);
            }
        }
        return;
    }
    let cap_mb: usize = std::env::var("ND_CAP_MB").ok().and_then(|s| s.parse().ok()).unwrap_or(6000);
    let cap_s: u64 = std::env::var("ND_CAP_S").ok().and_then(|s| s.parse().ok()).unwrap_or(900);
    CAP.store(cap_mb * 1_000_000, Ordering::Relaxed);
    std::thread::spawn(move || {
        std::thread::sleep(std::time::Duration::from_secs(cap_s));
        let stage = STAGE.try_lock().map(|s| *s).unwrap_or("?");
        println!("RESULT time: over the limit ({cap_s} s) in stage '{stage}', memory {} MB", USED.load(Ordering::Relaxed) / 1_000_000);
        std::process::exit(4);
    });
    let days: u64 = args.get(2).and_then(|s| s.parse().ok()).unwrap_or(1);
    let offset: Vec<f32> = args.get(3).map(|s| s.split(',').filter_map(|v| v.parse().ok()).collect()).unwrap_or_default();
    let scale: f32 = args.get(4).and_then(|s| s.parse().ok()).unwrap_or(1.0);
    let start = SiteStart { offset: if offset.len() == 2 { [offset[0], offset[1]] } else { [0.0, 0.0] }, vertical_scale: scale, ..SiteStart::default() };
    let t_all = Instant::now();
    stage("landscape");
    let land = match Landscape::from_site(&bytes, &start) {
        Ok(l) => l,
        Err(e) => {
            println!("RESULT refused: {e}");
            return;
        }
    };
    stage("world");
    let mut w = World::new_on_site(WorldConfig::default(), land);
    let (entries, exits) = w.highway_ends();
    let ways = format!("highway ends {}+{}, rail ends {}", entries.len(), exits.len(), w.roads.rail_leaf_nodes().len());
    stage("demo district");
    let t = Instant::now();
    nd_sim::scenarios::demo_district(&mut w);
    let t_demo = t.elapsed().as_secs_f32();
    let refused = w.implement_refused.clone();
    let lots = w.lots.len();
    stage("run");
    let mut m = RuleBasedMind::default();
    let t = Instant::now();
    let mut worst = 0.0f32;
    for _ in 0..days * 1440 {
        let t1 = Instant::now();
        w.tick(&mut m);
        worst = worst.max(t1.elapsed().as_secs_f32() * 1000.0);
    }
    let tick = t.elapsed().as_secs_f32() * 1000.0 / (days.max(1) * 1440) as f32;
    stage("save");
    let mut gz = Vec::new();
    w.write_ron_gz(&mut gz).expect("save");
    stage("load");
    let back = World::from_save_bytes(&gz).expect("load");
    let mut same = back.citizens.len() == w.citizens.len() && back.lots.len() == w.lots.len();
    for k in 0..4000u32 {
        let p = Vec2::new((nd_sim::hash::mix(k as u64, 1) % 3600) as f32 - 1800.0, (nd_sim::hash::mix(k as u64, 2) % 3600) as f32 - 1800.0);
        same &= w.landscape.height(p).to_bits() == back.landscape.height(p).to_bits() && w.landscape.water_distance(p).to_bits() == back.landscape.water_distance(p).to_bits();
    }
    println!(
        "RESULT ok: {ways}; demo {t_demo:.1} s, {lots} lots{}, way in {}; day {days}: population {} buildings {} treasury {:.0}, tick {tick:.2} ms worst {worst:.0} ms; save {:.1} MB, loads the same: {same}; peak memory {} MB, {:.0} s",
        refused.map(|r| format!(" (refused: {r})")).unwrap_or_default(),
        w.has_way_in(),
        w.citizens.len(),
        w.buildings.len(),
        w.economy.treasury,
        gz.len() as f32 / 1e6,
        PEAK.load(Ordering::Relaxed) / 1_000_000,
        t_all.elapsed().as_secs_f32()
    );
}
