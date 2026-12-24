//! Does anything hold on to a number of the road network before? Takes a
//! city's longest drawn ways out, one at a time, each out of a copy of its
//! own, and lets the city run on after it. A stale number ends in a crash,
//! printed with the line that asked for it (`RoadNetwork::node` names its
//! caller). Not part of the game.
//!
//! cargo run --profile fast -p nd_sim --features probes --example cut_probe -- <save> [ticks 150] [ways 9] [at once 3]
use nd_minds::{HybridMind, MockBackend};
use nd_sim::plan::GestureId;
use nd_sim::World;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::sync::atomic::{AtomicUsize, Ordering};

std::thread_local!(static WHERE: std::cell::RefCell<String> = const { std::cell::RefCell::new(String::new()) });

/// Way `id` taken out and the city run on: what came of it.
fn cut(mut w: World, id: GestureId, ticks: usize) -> String {
    let mut minds = HybridMind::new(Box::new(MockBackend::default()));
    let mut at = "the works".to_string();
    let done = catch_unwind(AssertUnwindSafe(|| {
        w.remove_gesture(id);
        w.implement();
        if let Some(why) = &w.implement_refused {
            return format!("refused: {}", why.chars().take(90).collect::<String>());
        }
        for k in 0..ticks {
            let m = w.clock.minute_of_day();
            at = format!("tick {k}, {:02}:{:02}", m / 60, m % 60);
            w.tick(&mut minds);
        }
        format!("fine, {} pieces left", w.roads.alive_segments().count())
    }));
    done.unwrap_or_else(|_| format!("CRASH in {at}: {}", WHERE.with(|w| w.borrow().clone())))
}

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let n = |i: usize, d: usize| a.get(i).and_then(|s| s.parse().ok()).unwrap_or(d);
    let (ticks, ways, at_once) = (n(2, 150), n(3, 9), n(4, 3));
    let w = World::read_save(&a[1]).expect("load");
    let mut laid = std::collections::BTreeMap::<u64, (usize, f32)>::new();
    for (sid, s) in w.roads.alive_segments() {
        let Some(id) = s.way else { continue };
        let (p, q) = w.roads.segment_points(sid);
        let e = laid.entry(id).or_default();
        *e = (e.0 + 1, e.1 + p.distance(q));
    }
    let mut list: Vec<(u64, usize, f32)> = laid.into_iter().map(|(id, (k, m))| (id, k, m)).collect();
    list.sort_by(|a, b| b.2.total_cmp(&a.2).then(a.0.cmp(&b.0)));
    list.truncate(ways);
    std::panic::set_hook(Box::new(|i| WHERE.with(|w| *w.borrow_mut() = i.to_string().replace('\n', " "))));
    let next = AtomicUsize::new(0);
    std::thread::scope(|s| {
        for _ in 0..at_once {
            s.spawn(|| {
                while let Some(&(id, k, m)) = list.get(next.fetch_add(1, Ordering::Relaxed)) {
                    let came = cut(w.exact_copy(), GestureId(id), ticks);
                    println!("{}: way {id} ({k} pieces, {:.1} km) out: {came}", a[1].rsplit(['/', '\\']).next().unwrap_or(""), m / 1000.0);
                }
            });
        }
    });
}
