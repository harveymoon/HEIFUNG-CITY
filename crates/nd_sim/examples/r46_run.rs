//! [r46-estates] A city run on for some weeks, a line of figures a day: the
//! same probe on main and on the branch (`// [housing]` lines are cut out for
//! main). Not part of the game; goes when the round merges.
//!
//! r46_run <save.ron | new:<seed>[:<blocks>]> <days> [out.ron]

use nd_minds::RuleBasedMind;
use nd_sim::{Gesture, LandUse, Vec2, World, WorldConfig};
use std::time::Instant;

fn q(v: &mut [f32], f: f32) -> f32 {
    if v.is_empty() {
        return 0.0;
    }
    v.sort_by(f32::total_cmp);
    v[((v.len() - 1) as f32 * f).round() as usize]
}

fn street(a: Vec2, b: Vec2) -> Gesture {
    Gesture::Road { points: vec![a, b], lanes_fwd: 1, lanes_bwd: 1, curved: false, kind: nd_sim::roads::RoadKind::Street, elevation: Vec::new(), car_only: None }
}

/// A new town of `nx` by 6 blocks of 130 by 100 m: homes in the Hong Kong
/// look west and in the Chinese look north, suburbs east, shops and works
/// between.
fn town(seed: u64, nx: i32) -> World {
    let mut w = World::new(WorldConfig { seed, ..WorldConfig::default() });
    w.grant_treasury(3.0e6);
    let ny = 6;
    let (bw, bh) = (130.0, 100.0);
    let at = |i: i32, j: i32| Vec2::new((i as f32 - nx as f32 * 0.5) * bw, (j as f32 - ny as f32 * 0.5) * bh);
    w.start_project();
    for i in 0..=nx {
        w.add_gesture(street(at(i, 0), at(i, ny)));
    }
    for j in 0..=ny {
        w.add_gesture(street(at(0, j), at(nx, j)));
    }
    w.implement();
    if let Some(why) = &w.implement_refused {
        eprintln!("streets refused: {why}");
    }
    w.start_project();
    for i in 0..nx {
        for j in 0..ny {
            let (a, b) = (at(i, j) + Vec2::splat(6.0), at(i + 1, j + 1) - Vec2::splat(6.0));
            let lu = match (i * 7 + j * 3) % 9 {
                2 | 7 => LandUse::Commercial,
                4 if j < 2 => LandUse::Industrial,
                5 => LandUse::Industrial,
                8 if j == 3 => LandUse::Park,
                _ => LandUse::Residential,
            };
            w.add_gesture(Gesture::Zone { polygon: vec![a, Vec2::new(b.x, a.y), b, Vec2::new(a.x, b.y)], land_use: lu });
        }
    }
    w.implement();
    if let Some(why) = &w.implement_refused {
        eprintln!("zones refused: {why}");
    }
    for (name, spec, x0, x1, y0, y1) in [
        ("Jade Bay", nd_sim::districts::ResidentialSpec::Kowloon, 0, nx / 2, 0, 4),
        ("Lantern Row", nd_sim::districts::ResidentialSpec::Lantern, 0, nx / 2, 4, ny),
        ("Elm Park", nd_sim::districts::ResidentialSpec::Suburban, nx / 2, nx, 0, ny),
    ] {
        let d = w.create_district(Some(name.into())).expect("a district");
        let (a, b) = (at(x0, y0), at(x1, y1));
        w.paint_district_polygon(&[a, Vec2::new(b.x, a.y), b, Vec2::new(a.x, b.y)], d).expect("painted");
        w.set_district_policy(d, nd_sim::world::PolicyChange { residential: Some(Some(spec)), ..Default::default() }).expect("policy");
    }
    let mut lots: Vec<_> = w.lots.iter().filter(|(_, l)| l.usable() && l.land_use == LandUse::Industrial && l.building.is_none() && l.area() >= 600.0).map(|(id, l)| (id, l.area())).collect();
    lots.sort_by(|a, b| (a.1 - nd_sim::power::COAL_REFERENCE_AREA).abs().total_cmp(&(b.1 - nd_sim::power::COAL_REFERENCE_AREA).abs()));
    let mut built = 0;
    for (lot, _) in lots {
        if built < 2 && w.build_power(lot, nd_sim::PowerPlantKind::Coal).is_ok() {
            built += 1;
        }
    }
    eprintln!("new town: {} lots, {built} plants, treasury {:.0}", w.lots.len(), w.economy.treasury);
    w
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let days: u64 = args.get(2).and_then(|s| s.parse().ok()).unwrap_or(40);
    let mut w = match args[1].strip_prefix("new:") {
        Some(s) => {
            let mut p = s.split(':').filter_map(|v| v.parse::<u64>().ok());
            town(p.next().unwrap_or(1), p.next().unwrap_or(8) as i32)
        }
        None => World::read_save(&args[1]).expect("load"),
    };
    let mut minds = RuleBasedMind::default();
    let first = w.clock.day();
    for _ in 0..days {
        let day = w.clock.day();
        let (mut times, mut on_road, mut still, mut long) = (Vec::new(), Vec::new(), Vec::new(), Vec::new());
        while w.clock.day() == day {
            let t = Instant::now();
            w.tick(&mut minds);
            times.push(t.elapsed().as_secs_f32() * 1000.0);
            w.drain_events();
            if w.clock.tick % 15 == 0 {
                on_road.push(w.traffic.cars.len() as f32);
                still.push(w.traffic.cars.values().filter(|c| c.v < 0.5 && c.stalled > 60.0).count() as f32);
                long.push(w.traffic.cars.values().filter(|c| c.v < 0.5 && c.stalled > 480.0).count() as f32);
            }
        }
        let mean = |v: &[f32]| v.iter().sum::<f32>() / v.len().max(1) as f32;
        let e = &w.economy;
        let n = w.citizens.len().max(1) as f32;
        let mood = w.citizens.values().map(|c| c.mood).sum::<f32>() / n;
        let low = w.citizens.values().filter(|c| c.mood < 0.3).count() as f32 / n;
        let hungry = w.citizens.values().filter(|c| c.hungry_days >= 2).count();
        let sites = w.buildings.values().filter(|b| b.construction.is_some()).count();
        let floors = w.buildings.values().filter(|b| b.homes > 0 && b.operating()).map(|b| b.floors as f32).sum::<f32>() / w.buildings.values().filter(|b| b.homes > 0 && b.operating()).count().max(1) as f32;
        let empty_homes_new = w.buildings.values().filter(|b| b.homes > 0 && b.operating() && b.households.is_empty()).count();
        let mut line: Vec<String> = Vec::new();
        let mut put = |k: &str, v: f64| line.push(format!("\"{k}\": {}", (v * 1000.0).round() / 1000.0));
        for (k, v) in [
            ("day", (day - first + 1) as f64), ("people", w.citizens.len() as f64), ("households", e.households as f64), ("homes", e.homes_total as f64), ("free", e.homes_free as f64), ("building", e.homes_building as f64),
            ("wanted", w.homes_wanted() as f64), ("homeless", w.homeless_people() as f64), ("unhoused", e.unhoused as f64), ("jobs", e.jobs_total as f64), ("jobs_free", e.jobs_free as f64), ("unemployed", e.unemployed as f64),
            ("treasury", e.treasury as f64), ("mood", mood as f64), ("low_mood", low as f64), ("starving", hungry as f64), ("displaced", e.displaced_total as f64), ("left", e.emigrated_total as f64),
            ("sites", sites as f64), ("floors", floors as f64), ("empty_houses", empty_homes_new as f64), ("buyouts", w.estate.stats.buyouts_total as f64),
            ("cars", mean(&on_road) as f64), ("still", mean(&still) as f64), ("stuck", mean(&long) as f64),
            ("tick", mean(&times) as f64), ("p95", q(&mut times, 0.95) as f64), ("max", q(&mut times, 1.0) as f64),
        ] {
            put(k, v);
        }
        let (city, by) = w.housing_tally(); // [housing]
        let l = &w.estate.housing_log; // [housing]
        put("share", city.share() as f64); // [housing]
        line.push(format!("\"by_district\": {{{}}}", by.iter().map(|(d, t)| format!("\"{d:?}\": {:.3}", t.share())).collect::<Vec<_>>().join(", "))); // [housing]
        line.push(format!("\"log\": {{\"started\": {}, \"finished\": {}, \"stopped\": {}, \"resumed\": {}, \"taken_over\": {}}}", l.started, l.finished, l.stopped, l.resumed, l.taken_over)); // [housing]
        let es: Vec<String> = w.estate.housing.values().map(|e| { let (stand, lived) = w.housing_lived_in(e); format!("{{\"name\": \"{}\", \"plan\": \"{:?}\", \"blocks\": {}, \"floors\": {}, \"state\": \"{}\", \"phase\": \"{}/{}\", \"homes\": {}, \"sold\": {}, \"stand\": {stand}, \"lived\": {lived}, \"price\": {:.0}, \"money\": {:.0}, \"loan\": {:.0}, \"wait\": {}, \"started\": {}, \"stops\": {}}}", e.name, e.design.plan, e.blocks.len(), e.design.floors, if w.housing_stands_empty(e) { "empty" } else { e.state.key() }, e.phase + 1, e.phases(), e.homes(), e.sales.sold, e.sales.price, e.sales.money, e.sales.loan, e.sales.buyers.len(), e.started_day, e.sales.stops) }).collect(); // [housing]
        line.push(format!("\"estates\": [{}]", es.join(", "))); // [housing]
        println!("{{{}}}", line.join(", "));
    }
    if let Some(out) = args.get(3) {
        std::fs::write(out, w.to_ron().expect("save")).expect("write");
    }
}
