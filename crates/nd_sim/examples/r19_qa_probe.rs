//! [r19-qa] QA probe: load a save, run `hours` and report anything broken:
//! a panic in a tick, NaN / infinite positions, money or counts gone NaN,
//! vehicles that have not moved for hours (where, on what kind of street,
//! dead end or not), and the day's population and treasury.
//!
//! cargo run --profile fast -p nd_sim --example r19_qa_probe -- save.ron [hours] [out.ron]

use nd_sim::traffic::{CarId, LaneKind};
use nd_sim::World;
use std::collections::HashMap;

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let src = args.get(1).cloned().expect("save path");
    let hours: u64 = args.get(2).and_then(|s| s.parse().ok()).unwrap_or(24);
    let mut w = World::read_save(&src).expect("load");
    let mut minds = nd_minds::RuleBasedMind::default();
    let start = w.clock.tick;
    println!("loaded: day {} {:02}:{:02} tick {start} people {} treasury {:.0}", w.clock.day(), w.clock.hour(), w.clock.minute_of_day() % 60, w.citizens.len(), w.economy.treasury);
    let end = start + hours * 60;
    // PERTURB=k: the first k ticks with the idle mind (nobody decides
    // anything new for k minutes), a harmless nudge to measure how far the
    // day's outcome swings from small differences.
    let perturb: u64 = std::env::var("PERTURB").ok().and_then(|s| s.parse().ok()).unwrap_or(0);
    for _ in 0..perturb {
        w.tick(&mut nd_sim::mind::IdleMind);
    }
    // car -> (pos, tick it was last seen moving)
    let mut still: HashMap<CarId, (nd_sim::Vec2, u64)> = HashMap::new();
    let t0 = std::time::Instant::now();
    while w.clock.tick < end {
        let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| w.tick(&mut minds)));
        if r.is_err() {
            println!("PANIC at tick {}", w.clock.tick);
            return;
        }
        let tick = w.clock.tick;
        for (id, c) in w.traffic.cars.iter() {
            let e = still.entry(id).or_insert((c.pos, tick));
            if c.pos.distance(e.0) > 1.0 {
                *e = (c.pos, tick);
            }
        }
        still.retain(|id, _| w.traffic.cars.contains_key(*id));
        if tick % 60 == 0 {
            let bad_cit = w.citizens.iter().filter(|(_, c)| !c.pos.is_finite() || !c.savings.is_finite()).count();
            let bad_car = w.traffic.cars.iter().filter(|(_, c)| !c.pos.is_finite() || !c.v.is_finite() || !c.s.is_finite()).count();
            let bad_hh = w.households.iter().filter(|(_, h)| !h.money.is_finite()).count();
            let stuck2h = still.values().filter(|(_, t)| tick - t >= 120).count();
            println!(
                "day {} {:02}:00 pop {} treasury {:.0} cars {} stuck>2h {} | nan citizens {} cars {} households {} | {:.0}s",
                w.clock.day(),
                w.clock.hour(),
                w.citizens.len(),
                w.economy.treasury,
                w.traffic.cars.len(),
                stuck2h,
                bad_cit,
                bad_car,
                bad_hh,
                t0.elapsed().as_secs_f32()
            );
            if !w.economy.treasury.is_finite() {
                println!("TREASURY NOT FINITE");
            }
        }
    }
    // The vehicles stuck longest: where and what street.
    let tick = w.clock.tick;
    let mut rows: Vec<_> = still.iter().filter(|(_, (_, t))| tick - t >= 120).collect();
    rows.sort_by_key(|(_, (_, t))| *t);
    println!("stuck >= 2 h at the end: {}", rows.len());
    let near_ramp = rows.iter().filter(|(_, (p, _))| p.distance(nd_sim::Vec2::new(70.0, 430.0)) < 150.0).count();
    println!("of them within 150 m of (70,430): {near_ramp}");
    for (id, (p, t)) in rows.iter().take(40) {
        let c = &w.traffic.cars[**id];
        let lane = c.route.get(c.idx).copied();
        let what = lane.map(|l| match w.traffic.net.lanes[l as usize].kind {
            LaneKind::Road { segment, .. } => {
                let s = w.roads.segment(segment);
                let (na, nb) = (w.roads.node(s.a), w.roads.node(s.b));
                format!("seg {} {:?} ends {}/{} ways", segment.0, s.kind, na.segments.len(), nb.segments.len())
            }
            LaneKind::Connector { node, .. } => format!("junction {}", node.0),
        });
        let kind = if c.bus.is_some() { "bus" } else if c.cargo.is_some() { "truck(cargo)" } else if slotmap::Key::is_null(&c.citizen) { "city/truck" } else { "car" };
        println!(
            "  {:?} {kind} errand {:?} at ({:.0},{:.0}) still {} min wait {:?} stalled {:.0}s idx {}/{} {}",
            id,
            c.errand,
            p.x,
            p.y,
            tick - t,
            c.wait,
            c.stalled,
            c.idx,
            c.route.len(),
            what.unwrap_or_default()
        );
    }
    println!("end: day {} people {} treasury {:.0} took {:.0}s", w.clock.day(), w.citizens.len(), w.economy.treasury, t0.elapsed().as_secs_f32());
    if let Some(out) = args.get(3) {
        w.write_ron_gz(std::fs::File::create(out).expect("create")).expect("save");
        println!("saved {out}");
    }
}
