//! [r23-trains] The demo district's railway over 8 days (or the days given): freight trains,
//! where their routes double back, stands and trains standing still long.
//! Not part of the game.
use nd_minds::RuleBasedMind;
use nd_sim::{World, WorldConfig};

fn main() {
    let mut w = World::new(WorldConfig::default());
    w.drain_events();
    nd_sim::scenarios::demo_district(&mut w);
    let mut minds = RuleBasedMind::default();
    let mut seen = std::collections::HashSet::new();
    let mut still: std::collections::HashMap<nd_sim::TrainId, (f32, u64)> = Default::default();
    let days: u64 = std::env::args().nth(1).and_then(|s| s.parse().ok()).unwrap_or(8);
    for _ in 0..days * 1440 {
        w.tick(&mut minds);
        for (id, t) in w.rail.trains.iter() {
            if seen.insert(id) {
                println!("d{} {:02}:{:02} {:?} {:?} cars {} folds {:?} shunts {} branch {:?} stops {:?}", w.clock.day(), w.clock.hour(), w.clock.minute_of_day() % 60, id, t.kind, t.cars, t.turn.folds.iter().map(|f| f.round()).collect::<Vec<_>>(), t.turn.shunts.len(), t.branch.map(|(a, b)| (a.round(), b.round())), t.stops.iter().map(|s| s.1.round()).collect::<Vec<_>>());
            }
            let e = still.entry(id).or_insert((t.s, w.clock.tick));
            if (e.0 - t.s).abs() > 0.5 {
                *e = (t.s, w.clock.tick);
            } else if w.clock.tick - e.1 == 60 && t.dwell <= 0.0 && t.turn.wait <= 0.0 {
                println!("  STILL 1h: {:?} {:?} s {:.0} held {} state {:?} head {:?} reserved {:?}", id, t.kind, t.s, t.held, w.rail.state(id), t.head(), t.turn.reserved);
            } else if w.clock.tick - e.1 == 180 {
                println!("  STILL 3h: {:?} {:?} s {:.0} dwell {:.0} held {} state {:?} head {:?}", id, t.kind, t.s, t.dwell, t.held, w.rail.state(id), t.head());
            }
        }
    }
    println!("{:?}", w.rail.stats);
}
