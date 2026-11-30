//! [sc-street] Before/after check for a sim change: loads a save, runs it
//! for some game days with the game's mind (mock backend, as the soak
//! probe) and prints, at the start and after each day: population,
//! treasury, yesterday's trips by car and by train, train calls and the
//! headroom under the lowest grade crossings.
//!
//! cargo run --profile fast -p nd_procgen --example scale_sim_day -- <save.ron> <days>
use nd_minds::{HybridMind, MockBackend};
use nd_sim::citizens::TripMode;
use nd_sim::World;

fn headroom(w: &World) -> (usize, f32) {
    let mut low = f32::MAX;
    let mut n = 0;
    for c in w.roads.grade_crossings() {
        let (zu, zl) = (w.road_height(c.upper.0, c.upper.1), w.road_height(c.lower.0, c.lower.1));
        let over = if zu >= zl { c.upper.0 } else { c.lower.0 };
        let (o, u) = (w.roads.segment(over), w.roads.segment(if zu >= zl { c.lower.0 } else { c.upper.0 }));
        if o.tunnel || u.tunnel {
            continue;
        }
        // The decks `terrain::works` draws: a raised way (a path's too) on
        // the 1.2 m viaduct deck, any other upper way of an underpass on
        // the 1.4 m bridge deck. (The 0.45 m deck is the junction
        // footbridge's, never a way's.)
        let deck = if o.viaduct { 1.2 } else { 1.4 };
        let h = (zu - zl).abs() - deck - 0.05;
        n += (h < 4.5) as usize;
        low = low.min(h);
    }
    (n, low)
}

fn line(w: &World, label: &str) {
    let s = &w.vehicles.stats;
    let (n, low) = headroom(w);
    let plats: Vec<f32> = w.buildings.values().filter_map(|b| b.rail.as_ref()).map(|l| l.platform[0].distance(l.platform[1]).round()).collect();
    println!(
        "{label}: day {} {} pop {} treasury {:.0} buildings {} | yesterday car trips {} train {} walk {} bus {} | cars {} trains {} | headroom: {n} crossings under 4.5 m, lowest {low:.2} m | platforms {plats:?}",
        w.clock.day() + 1,
        w.clock.format_hhmm(),
        w.citizens.len(),
        w.economy.treasury,
        w.buildings.len(),
        s.trips_yesterday[TripMode::Car.index()],
        s.trips_yesterday[TripMode::Train.index()],
        s.trips_yesterday[TripMode::Walk.index()],
        s.trips_yesterday[TripMode::Bus.index()],
        w.traffic.cars.len(),
        w.rail.trains.len(),
    );
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let mut w = World::read_save(&args[1]).expect("load");
    let days: u64 = args.get(2).and_then(|s| s.parse().ok()).unwrap_or(1);
    let mut minds = HybridMind::new(Box::new(MockBackend::default()));
    line(&w, "start");
    let start = w.clock.tick;
    for d in 1..=days {
        while w.clock.tick < start + d * 1440 {
            w.tick(&mut minds);
            w.drain_events();
        }
        line(&w, &format!("after day {d}"));
    }
}
