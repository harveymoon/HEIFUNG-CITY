//! [r23-trains] Probe for freight trains at dead-end yards: where routes
//! double back, whether a train's vehicles ever pass through one another,
//! and the yard calls (stand, crane moves) over a run. Not part of the game.
//!
//! `train_turn_probe <save.ron> [hours=24]`
use nd_minds::{HybridMind, MockBackend};
use nd_sim::rail::TrainKind;
use nd_sim::World;
use std::collections::HashMap;

fn folds(poly: &[glam::Vec2]) -> Vec<(f32, glam::Vec2)> {
    let mut out = Vec::new();
    let mut acc = 0.0;
    for i in 1..poly.len().saturating_sub(1) {
        acc += poly[i - 1].distance(poly[i]);
        let a = (poly[i] - poly[i - 1]).normalize_or_zero();
        let b = (poly[i + 1] - poly[i]).normalize_or_zero();
        if a.dot(b) < -0.5 {
            out.push((acc, poly[i]));
        }
    }
    out
}

/// Vehicles of one train closer than a car apart that are not neighbours:
/// the train running through itself.
fn overlaps(t: &nd_sim::rail::Train) -> usize {
    let n = t.cars as usize + 1;
    let p: Vec<glam::Vec2> = (0..n).map(|k| t.vehicle_pose(k).0).collect();
    let mut bad = 0;
    for i in 0..n {
        for j in i + 2..n {
            // Vehicles still off the ends of the route (entering, leaving)
            // stand clamped at its end points: not counted.
            let off = |q: glam::Vec2| q.distance(t.poly[0]) < 12.0 || q.distance(*t.poly.last().unwrap()) < 12.0;
            if p[i].distance(p[j]) < 6.0 && !off(p[i]) && !off(p[j]) {
                bad += 1;
            }
        }
    }
    bad
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let hours: u64 = args.get(2).and_then(|s| s.parse().ok()).unwrap_or(24);
    let mut w = World::read_save(&args[1]).expect("load");
    let mut minds = HybridMind::new(Box::new(MockBackend::default()));
    println!("load day {} {:02}:{:02} pop {} treasury {:.0} secs/tick {}", w.clock.day(), w.clock.hour(), w.clock.minute_of_day() % 60, w.citizens.len(), w.economy.treasury, w.config.traffic_seconds_per_tick);
    for (b, bl) in w.buildings.iter().filter(|(_, b)| b.rail.as_ref().is_some_and(|l| l.kind == nd_sim::RailFacility::FreightYard)) {
        let l = bl.rail.as_ref().unwrap();
        println!("  yard {:?} {} platform ({:.0},{:.0})-({:.0},{:.0}) works {}", b, bl.name, l.platform[0].x, l.platform[0].y, l.platform[1].x, l.platform[1].y, l.works());
    }
    let (mut calls, mut overlap_ticks, mut overlap_max) = (0usize, 0usize, 0usize);
    let mut seen: HashMap<nd_sim::TrainId, (u64, Vec<(f32, glam::Vec2)>)> = HashMap::new();
    let mut stands: Vec<(String, f32, usize)> = Vec::new();
    let mut dwelling: HashMap<nd_sim::TrainId, Option<nd_sim::BuildingId>> = HashMap::new();
    let mut freight_trains = 0;
    let (pop0, tr0) = (w.citizens.len(), w.economy.treasury);
    let secs = w.config.traffic_seconds_per_tick;
    let mut still: HashMap<nd_sim::TrainId, (f32, u64)> = HashMap::new();
    let mut stuck = 0;
    let mut stuck_1h = 0;
    for m in 0..hours * 60 {
        if m > 0 && m % 1440 == 0 {
            println!("day mark {}: day {} pop {} treasury {:.0} yard calls {calls} freight trains {freight_trains} stuck 1h {stuck_1h} orders waiting {}", m / 1440, w.clock.day(), w.citizens.len(), w.economy.treasury, w.rail.orders.len());
        }
        w.tick(&mut minds);
        for (id, t) in w.rail.trains.iter() {
            let e = still.entry(id).or_insert((t.s, w.clock.tick));
            if (e.0 - t.s).abs() > 0.5 || t.dwell > 0.0 {
                *e = (t.s, w.clock.tick);
            } else if w.clock.tick - e.1 == 60 && t.turn.wait <= 0.0 {
                stuck_1h += 1;
                println!("  STILL 1h: {:?} {:?} s {:.0} state {:?} head {:?} reserved {:?}", id, t.kind, t.s, w.rail.state(id), t.head(), t.turn.reserved);
            } else if w.clock.tick - e.1 == 180 {
                stuck += 1;
                println!("  STILL 3h: {:?} {:?} s {:.0} state {:?} head {:?}", id, t.kind, t.s, w.rail.state(id), t.head());
            }
            if !seen.contains_key(&id) {
                let f = folds(&t.poly);
                if t.kind == TrainKind::Freight {
                    freight_trains += 1;
                    println!("  t{} freight train {:?} cars {} len {:.0} route {:.0} m folds {:?} stops {:?}", w.clock.tick, id, t.cars, t.length(), t.total(), f.iter().map(|(s, p)| (s.round(), p.x.round(), p.y.round())).collect::<Vec<_>>(), t.stops.iter().map(|s| s.1.round()).collect::<Vec<_>>());
                }
                seen.insert(id, (w.clock.tick, f));
            }
            let o = overlaps(t);
            if o > 0 {
                overlap_ticks += 1;
                overlap_max = overlap_max.max(o);
            }
            let at = t.dwelling_at();
            let was = dwelling.insert(id, at).flatten();
            if t.kind == TrainKind::Freight && at.is_some() && was != at {
                calls += 1;
                let moves = t.boxes.iter().filter(|b| b.lift != nd_sim::rail::Lift::Aboard).count();
                stands.push((w.buildings.get(at.unwrap()).map(|b| b.name.clone()).unwrap_or_default(), t.dwell_total / secs, moves));
            }
        }
    }
    println!("after {hours} h: day {} {:02}:{:02} pop {} (was {pop0}) treasury {:.0} (was {tr0:.0})", w.clock.day(), w.clock.hour(), w.clock.minute_of_day() % 60, w.citizens.len(), w.economy.treasury);
    println!("  freight trains {freight_trains}, yard calls {calls}, ticks with a train through itself {overlap_ticks} (worst {overlap_max} pairs)");
    let tot_min: f32 = stands.iter().map(|s| s.1).sum();
    let tot_moves: usize = stands.iter().map(|s| s.2).sum();
    for s in &stands {
        println!("    call at {}: stand {:.0} min, {} crane moves", s.0, s.1, s.2);
    }
    if tot_min > 0.0 {
        println!("  stands total {:.0} min, {} moves, {:.1} moves/h", tot_min, tot_moves, tot_moves as f32 / (tot_min / 60.0));
    }
    println!("  trains standing 1 h or more (not at a call): {stuck_1h}; 3 h or more: {stuck}");
    println!("  rail stats {:?}", w.rail.stats);
    println!("  orders waiting {}", w.rail.orders.len());
}
