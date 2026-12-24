//! [r46-estates] A city run on for some weeks, a line of figures a day: the
//! same probe on main and on the branch (`// [housing]` lines are cut out for
//! main). Not part of the game; goes when the round merges.
//!
//! r46_run <save.ron | new:<seed>[:<look>[:<rows>[:homes]]]> <days> [out.ron]
//! (`rows`: how often the player adds a row of blocks to the town, 0 to 4;
//! `homes`: the later rows are all homes and bring no work.)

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

/// A new small town: the demo's five by five streets in a Hong Kong look,
/// with a school, a clinic, police, fire and two small parks.
fn town(seed: u64, look: &str) -> World {
    let mut w = World::new(WorldConfig { seed, ..WorldConfig::default() });
    w.grant_treasury(3.0e6);
    nd_sim::scenarios::demo_district(&mut w);
    let spec = match look {
        "lantern" => nd_sim::districts::ResidentialSpec::Lantern,
        "suburban" => nd_sim::districts::ResidentialSpec::Suburban,
        "luxe" => nd_sim::districts::ResidentialSpec::SkylineLuxe,
        _ => nd_sim::districts::ResidentialSpec::Kowloon,
    };
    let d = w.create_district(Some("Jade Bay".into())).expect("a district");
    w.paint_district_polygon(&[Vec2::new(-280.0, -280.0), Vec2::new(980.0, -280.0), Vec2::new(980.0, 280.0), Vec2::new(-280.0, 280.0)], d).expect("painted");
    w.set_district_policy(d, nd_sim::world::PolicyChange { residential: Some(Some(spec)), ..Default::default() }).expect("policy");
    let mut built = Vec::new();
    for kind in [nd_sim::services::ServiceKind::School, nd_sim::services::ServiceKind::Health, nd_sim::services::ServiceKind::Police, nd_sim::services::ServiceKind::Fire, nd_sim::services::ServiceKind::TrashDepot] {
        let mut lots: Vec<_> = w.lots.iter().filter(|(_, l)| l.usable() && l.building.is_none() && l.land_use == LandUse::Civic).map(|(id, l)| (id, l.area())).collect();
        lots.sort_by(|a, b| b.1.total_cmp(&a.1));
        built.push((kind.label(), lots.iter().any(|(l, _)| w.build_service(*l, kind, nd_sim::Tier::Mid).is_ok())));
    }
    eprintln!("new small town: {} lots, {built:?}, a way in: {}, treasury {:.0}", w.lots.len(), w.has_way_in(), w.economy.treasury);
    w
}

/// The town grows by a row of four blocks to the east, homes but for one.
fn grow(w: &mut World, k: i32, homes: bool) {
    let x = 280.0 + k as f32 * 140.0;
    w.start_project();
    for j in -2..=2 {
        let y = j as f32 * 140.0;
        w.add_gesture(street(Vec2::new(x, y), Vec2::new(x + 140.0, y)));
    }
    w.add_gesture(street(Vec2::new(x + 140.0, -280.0), Vec2::new(x + 140.0, 280.0)));
    for (j, lu) in [LandUse::Residential, LandUse::Residential, if homes { LandUse::Residential } else if k % 2 == 0 { LandUse::Commercial } else { LandUse::Industrial }, LandUse::Residential].into_iter().enumerate() {
        let (cx, cy) = (x + 70.0, -210.0 + j as f32 * 140.0);
        w.add_gesture(Gesture::Zone { polygon: vec![Vec2::new(cx - 65.0, cy - 65.0), Vec2::new(cx + 65.0, cy - 65.0), Vec2::new(cx + 65.0, cy + 65.0), Vec2::new(cx - 65.0, cy + 65.0)], land_use: lu });
    }
    w.implement();
    if let Some(why) = &w.implement_refused {
        eprintln!("row {k} refused: {why}");
    }
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let days: u64 = args.get(2).and_then(|s| s.parse().ok()).unwrap_or(40);
    let mut w = match args[1].strip_prefix("new:") {
        Some(s) => {
            let mut p = s.split(':');
            let seed = p.next().and_then(|v| v.parse().ok()).unwrap_or(1);
            town(seed, p.next().unwrap_or("kowloon"))
        }
        None => World::read_save(&args[1]).expect("load"),
    };
    let mut minds = RuleBasedMind::default();
    let first = w.clock.day();
    for _ in 0..days {
        let day = w.clock.day();
        // The player lays out more of the town as it fills.
        if args[1].starts_with("new:") {
            let rows: usize = args[1].split(':').nth(3).and_then(|s| s.parse().ok()).unwrap_or(4);
            for (k, on) in [8, 16, 24, 32].into_iter().enumerate().take(rows) {
                if day - first == on {
                    grow(&mut w, k as i32, args[1].ends_with(":homes"));
                }
            }
        }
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
        line.push(format!("\"log\": {{\"started\": {}, \"finished\": {}, \"stopped\": {}, \"resumed\": {}, \"taken_over\": {}, \"empty\": {}}}", l.started, l.finished, l.stopped, l.resumed, l.taken_over, l.empty)); // [housing]
        let es: Vec<String> = w.estate.housing.values().map(|e| { let (stand, lived) = w.housing_lived_in(e); format!("{{\"name\": \"{}\", \"plan\": \"{:?}\", \"blocks\": {}, \"floors\": {}, \"state\": \"{}\", \"phase\": \"{}/{}\", \"homes\": {}, \"sold\": {}, \"stand\": {stand}, \"lived\": {lived}, \"price\": {:.0}, \"money\": {:.0}, \"loan\": {:.0}, \"wait\": {}, \"started\": {}, \"stops\": {}}}", e.name, e.design.plan, e.blocks.len(), e.design.floors, if w.housing_stands_empty(e) { "empty" } else { e.state.key() }, e.phase + 1, e.phases(), e.homes(), e.sales.sold, e.sales.price, e.sales.money, e.sales.loan, e.sales.buyers.len(), e.started_day, e.sales.stops) }).collect(); // [housing]
        line.push(format!("\"estates\": [{}]", es.join(", "))); // [housing]
        println!("{{{}}}", line.join(", "));
    }
    if let Some(out) = args.get(3) {
        std::fs::write(out, w.to_ron().expect("save")).expect("write");
    }
}
