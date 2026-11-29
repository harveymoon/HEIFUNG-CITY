//! [r21-speed] Where a load's time goes: the read, the gunzip, the RON
//! parse and each step of `after_load` (with `--features profile`). Not
//! part of the game.
//!
//! `cargo run --profile fast -p nd_sim --features profile --example load_probe -- <save.ron> [repeats]`
use std::time::Instant;

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let path = &args[1];
    let reps: usize = args.get(2).and_then(|s| s.parse().ok()).unwrap_or(1);
    for _ in 0..reps {
        let t = Instant::now();
        let bytes = std::fs::read(path).expect("read");
        let read = t.elapsed().as_secs_f64() * 1000.0;
        let t = Instant::now();
        let text = nd_sim::world::save_text(&bytes).expect("text");
        let gz = t.elapsed().as_secs_f64() * 1000.0;
        drop(bytes);
        let t = Instant::now();
        let w = nd_sim::World::from_ron(&text).expect("parse");
        let all = t.elapsed().as_secs_f64() * 1000.0;
        println!("read {read:.0} ms, gunzip {gz:.0} ms ({:.0} MB), from_ron {all:.0} ms; pop {}", text.len() as f64 / 1e6, w.citizens.len());
        #[cfg(feature = "profile")]
        {
            let mut rows: Vec<_> = nd_sim::prof::take().into_iter().filter(|(n, _)| n.starts_with("al_") || n.starts_with("rr_") || n.starts_with("load_") || n.starts_with("lr_")).collect();
            rows.sort_by(|a, b| b.1.total.total_cmp(&a.1.total));
            for (n, e) in rows.iter().take(25) {
                println!("  {n:<32} {:>8.1} ms ({} calls)", e.total * 1000.0, e.calls);
            }
        }
        // `ND_RESAVE=1`: save what loaded and load that again (does a
        // load's own fixing fire again on its own output?).
        if std::env::var_os("ND_RESAVE").is_some() {
            let text = w.to_save_ron().expect("save");
            let t = Instant::now();
            let _w2 = nd_sim::World::from_ron(&text).expect("reparse");
            println!("resaved and loaded again: {:.0} ms", t.elapsed().as_secs_f64() * 1000.0);
            #[cfg(feature = "profile")]
            {
                let mut rows: Vec<_> = nd_sim::prof::take().into_iter().filter(|(n, _)| n.starts_with("al_") || n.starts_with("rr_") || n.starts_with("load_") || n.starts_with("lr_")).collect();
                rows.sort_by(|a, b| b.1.total.total_cmp(&a.1.total));
                for (n, e) in rows.iter().take(8) {
                    println!("  {n:<32} {:>8.1} ms ({} calls)", e.total * 1000.0, e.calls);
                }
            }
        }
    }
}
