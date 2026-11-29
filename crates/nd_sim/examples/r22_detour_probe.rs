//! [r22-traffic] Why short drives go far: every private trip drive that
//! starts in a run, its route against the crow line, and for the worst
//! short ones the streets at each end (lanes each way), U-turns and turn-
//! arounds on the way. Not part of the game.
//! cargo run --profile fast -p nd_sim --example r22_detour_probe -- <save.ron> [ticks]
use nd_minds::RuleBasedMind;
use nd_sim::citizens::Activity;
use nd_sim::{Errand, World};
use std::collections::{HashMap, HashSet};

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let ticks: u64 = args.get(2).and_then(|s| s.parse().ok()).unwrap_or(300);
    let mut w = World::read_save(&args[1]).expect("load");
    let mut seg_of: HashMap<u32, nd_sim::roads::SegmentId> = HashMap::new();
    for (s, ls) in &w.traffic.net.segment_lanes {
        for &l in ls {
            seg_of.insert(l, *s);
        }
    }
    let mut minds = RuleBasedMind::default();
    let mut seen: HashSet<nd_sim::CarId> = HashSet::new();
    let (mut n, mut printed) = (0, 0);
    let mut kinds: HashMap<String, (u32, f32, f32)> = HashMap::new();
    for _ in 0..ticks {
        w.tick(&mut minds);
        for (id, c) in w.citizens.iter() {
            let Activity::Driving { car, to: Some(b), .. } = &c.activity else { continue };
            if !seen.insert(*car) {
                continue;
            }
            let Some(v) = w.traffic.cars.get(*car) else { continue };
            if v.errand != Errand::Trip || v.idx != 0 {
                continue;
            }
            let Some(dest) = w.building_entrance(*b) else { continue };
            let net = &w.traffic.net;
            let len: f32 = v.route.iter().map(|&l| net.lanes[l as usize].length).sum::<f32>() - v.s;
            let crow = v.pos.distance(dest);
            n += 1;
            let lanes = |l: u32| seg_of.get(&l).map(|s| { let g = w.roads.segment(*s); format!("{}+{}", g.lanes_fwd, g.lanes_bwd) }).unwrap_or("conn".into());
            let first = lanes(v.route[0]);
            let last = lanes(*v.route.last().unwrap());
            let uturns = v.route.iter().filter(|&&l| net.lanes[l as usize].uturn || net.lanes[l as usize].turnaround).count();
            let key = format!("{first}->{last}");
            let e = kinds.entry(key).or_default();
            e.0 += 1;
            e.1 += crow;
            e.2 += len;
            if crow < 500.0 && len > 3.0 * crow && printed < 25 {
                printed += 1;
                println!("{:?} from ({:.0},{:.0}) to ({:.0},{:.0}) crow {crow:.0} route {len:.0} lanes {} start {first} end {last} uturns {uturns} s {:.0}/{:.0}", id, v.pos.x, v.pos.y, dest.x, dest.y, v.route.len(), v.s, net.lanes[v.route[0] as usize].length);
            }
        }
    }
    println!("{n} drives");
    let mut k: Vec<_> = kinds.into_iter().collect();
    k.sort_by(|a, b| b.1 .0.cmp(&a.1 .0));
    for (key, (c, crow, len)) in k.iter().take(12) {
        println!("  {key:<10} {c:>5} crow {:.0} route {:.0} ({:.2}x)", crow / *c as f32, len / *c as f32, len / crow);
    }
}
