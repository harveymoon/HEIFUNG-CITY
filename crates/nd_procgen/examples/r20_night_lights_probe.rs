//! [r20-scene] PD8: the window lit share across a city by hour, as the
//! renderer computes it (`render/lights.rs update_window_lights`). Not part
//! of the game.
//!
//! `r20_night_lights_probe <save.ron> [hours=30]`: ticks the save forward and
//! prints, each sim hour, the mean lit share (plain and weighted by size), the
//! share of buildings under 10 % lit, and the citizens at home awake / asleep.
use nd_procgen::lights::{lit_share, Occupancy};
use nd_sim::mind::IdleMind;
use nd_sim::World;

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let hours: u64 = args.get(2).and_then(|s| s.parse().ok()).unwrap_or(30);
    let mut w = World::read_save(&args[1]).expect("load");
    println!("day {} pop {} buildings {}", w.clock.day(), w.citizens.len(), w.buildings.len());
    let mut minds = IdleMind;
    for _ in 0..hours {
        report(&w);
        for _ in 0..60 {
            w.tick(&mut minds);
        }
    }
}

fn report(w: &World) {
    let hour = w.clock.day_fraction() * 24.0;
    let mut counts: std::collections::HashMap<_, [u16; 4]> = Default::default();
    for c in w.citizens.values() {
        if let Some(h) = c.home {
            if c.inside != Some(h) {
                let e = counts.entry(h).or_insert([0; 4]);
                e[3] = e[3].saturating_add(1);
            }
        }
    }
    let (mut aw, mut sl, mut out) = (0, 0, 0);
    let (mut nohome, mut outdoors, mut visiting) = (0, 0, 0);
    for c in w.citizens.values() {
        let Some(b) = c.inside else {
            out += 1;
            if c.home.is_none() {
                nohome += 1;
            } else {
                outdoors += 1;
            }
            continue;
        };
        let k = if c.home == Some(b) {
            if c.asleep {
                sl += 1;
                1
            } else {
                aw += 1;
                0
            }
        } else if c.work == Some(b) {
            2
        } else {
            out += 1;
            visiting += 1;
            continue;
        };
        let e = counts.entry(b).or_insert([0; 4]);
        e[k] = e[k].saturating_add(1);
    }
    let (mut n, mut sum, mut wsum, mut wt, mut dark, mut homes_cap) = (0.0f32, 0.0f32, 0.0f32, 0.0f32, 0, 0.0f32);
    let (mut rn, mut rsum) = (0.0f32, 0.0f32);
    for (id, b) in w.buildings.iter() {
        let [awake, asleep, staff, away] = counts.get(&id).copied().unwrap_or([0; 4]);
        let o = Occupancy { homes: b.homes, jobs: b.jobs, awake_home: awake, asleep_home: asleep, away_home: away, staff_in: staff, visitors: b.visitors, open: b.opening_hours().contains(hour as u8), hour, powered: b.powered };
        let s = if b.operating() { lit_share(&o) } else { 0.0 };
        let size = (b.homes as f32 + b.jobs as f32).max(1.0);
        n += 1.0;
        sum += s;
        wsum += s * size;
        wt += size;
        homes_cap += b.homes as f32 * 1.6;
        if s < 0.1 {
            dark += 1;
        }
        if b.homes > 0 && b.jobs == 0 {
            rn += 1.0;
            rsum += s;
        }
    }
    println!("{:5.2}h lit mean {:.3} weighted {:.3} homes-only {:.3}; <10% lit {:.0}%; home awake {aw} asleep {sl} elsewhere {out}; homes x1.6 = {:.0}; elsewhere: no home {nohome}, out of doors {outdoors}, in another building {visiting}", hour, sum / n, wsum / wt, rsum / rn.max(1.0), dark as f32 * 100.0 / n, homes_cap);
}
