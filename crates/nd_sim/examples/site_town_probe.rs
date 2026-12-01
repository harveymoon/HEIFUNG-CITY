//! [r25-site2] A real town on a real place, for measuring how far the land
//! can go (rings of tiles bought): not part of the game.
//!
//! `site_town_probe town <site.hfsite> <east,north> <max days> <people> <out.ron>`
//!   lays a street grid of 20 x 20 blocks with mixed zoning over the start
//!   square, power plants and the way in, and runs until the town has that
//!   many people (or the days run out); saves it.
//! `site_town_probe rings <in.ron> <out prefix> <ring> [ring...]`
//!   buys the land ring by ring up to each ring given (timing every tile),
//!   lays a district on each side of the new ring (joined by a street),
//!   runs two game days, and saves `<prefix>_r<ring>.ron`; prints tile-buy
//!   times, tick time, save size (whole and with the site file apart) and
//!   load time. With the `profile` feature the slowest buy's sections too.

use nd_minds::RuleBasedMind;
use nd_sim::landscape::{tile_ring, Landscape, SiteStart};
use nd_sim::{Gesture, LandUse, Vec2, World, WorldConfig};
use std::time::Instant;

fn street(a: Vec2, b: Vec2) -> Gesture {
    Gesture::Road { points: vec![a, b], lanes_fwd: 1, lanes_bwd: 1, curved: false, kind: nd_sim::roads::RoadKind::Street, elevation: Vec::new(), car_only: None }
}

const USES: [LandUse; 16] = [
    LandUse::Residential, LandUse::Residential, LandUse::Commercial, LandUse::Residential,
    LandUse::Industrial, LandUse::Residential, LandUse::Entertainment, LandUse::Residential,
    LandUse::Residential, LandUse::Park, LandUse::Civic, LandUse::Commercial,
    LandUse::Residential, LandUse::Commercial, LandUse::Residential, LandUse::Residential,
];

/// A grid of `n` x `n` blocks of 140 m centred on `c`, zoned by the pattern.
fn grid(w: &mut World, c: Vec2, n: i32) {
    let half = n as f32 * 70.0;
    w.start_project();
    for i in 0..=n {
        let v = -half + i as f32 * 140.0;
        w.add_gesture(street(c + Vec2::new(-half, v), c + Vec2::new(half, v)));
        w.add_gesture(street(c + Vec2::new(v, -half), c + Vec2::new(v, half)));
    }
    for j in 0..n {
        for i in 0..n {
            let m = c + Vec2::new(-half + 70.0 + i as f32 * 140.0, -half + 70.0 + j as f32 * 140.0);
            if w.landscape.is_water(m) {
                continue;
            }
            let lu = USES[((i.rem_euclid(4)) + 4 * (j.rem_euclid(4))) as usize];
            w.add_gesture(Gesture::Zone { polygon: vec![m + Vec2::new(-65.0, -65.0), m + Vec2::new(65.0, -65.0), m + Vec2::new(65.0, 65.0), m + Vec2::new(-65.0, 65.0)], land_use: lu });
        }
    }
    w.implement();
    if let Some(why) = &w.implement_refused {
        println!("  grid at {c}: refused: {why}");
    }
}

fn power(w: &mut World, want: usize) {
    let mut lots: Vec<_> = w.lots.iter().filter(|(_, l)| l.usable() && l.land_use == LandUse::Industrial && l.building.is_none() && l.area() >= 600.0).map(|(id, l)| (id, l.area())).collect();
    lots.sort_by(|a, b| (a.1 - nd_sim::power::COAL_REFERENCE_AREA).abs().total_cmp(&(b.1 - nd_sim::power::COAL_REFERENCE_AREA).abs()));
    let mut built = 0;
    for (lot, _) in lots {
        if built >= want {
            break;
        }
        if w.build_power(lot, nd_sim::PowerPlantKind::Coal).is_ok() {
            built += 1;
        }
    }
    println!("  {built} coal plants");
}

fn day(w: &mut World, m: &mut RuleBasedMind) -> (f32, f32) {
    let t = Instant::now();
    let mut worst = 0.0f32;
    for _ in 0..1440 {
        let t1 = Instant::now();
        w.tick(m);
        worst = worst.max(t1.elapsed().as_secs_f32() * 1000.0);
    }
    (t.elapsed().as_secs_f32() * 1000.0 / 1440.0, worst)
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let mut m = RuleBasedMind::default();
    match args.get(1).map(String::as_str) {
        Some("town") => {
            let bytes = std::fs::read(&args[2]).expect("site file");
            let o: Vec<f32> = args[3].split(',').filter_map(|v| v.parse().ok()).collect();
            let (max_days, people): (u64, usize) = (args[4].parse().unwrap(), args[5].parse().unwrap());
            let land = Landscape::from_site(&bytes, &SiteStart { offset: [o[0], o[1]], ..SiteStart::default() }).expect("a start");
            let mut w = World::new_on_site(WorldConfig::default(), land);
            w.grant_treasury(5.0e7);
            let t = Instant::now();
            grid(&mut w, Vec2::ZERO, 20);
            println!("grid laid in {:.1} s: {} lots, {} road pieces ({} bridges)", t.elapsed().as_secs_f32(), w.lots.len(), w.roads.alive_segments().count(), w.roads.alive_segments().filter(|(_, s)| s.bridge).count());
            let line = w.landscape.site_ground().map(|s| s.highway.clone()).unwrap_or_default();
            let mut gates: Vec<Vec2> = (-10..=10).flat_map(|k| { let v = k as f32 * 140.0; [Vec2::new(v, 1400.0), Vec2::new(v, -1400.0), Vec2::new(1400.0, v), Vec2::new(-1400.0, v)] }).collect();
            if line.len() >= 2 {
                gates.sort_by(|a, b| nd_sim::geom::distance_to_polyline(*a, &line).total_cmp(&nd_sim::geom::distance_to_polyline(*b, &line)));
                let linked = gates.iter().any(|g| w.link_to_highway(*g));
                println!("  way in: linked {linked}, has way in {}", w.has_way_in());
            }
            w.grant_treasury(5.0e7);
            power(&mut w, 8);
            for d in 1..=max_days {
                let (tick, worst) = day(&mut w, &mut m);
                println!("day {d}: population {} buildings {} treasury {:.0} on road {} | tick {tick:.2} ms worst {worst:.0} ms", w.citizens.len(), w.buildings.len(), w.economy.treasury, w.traffic.cars.len());
                if w.economy.treasury < 2.0e6 {
                    w.grant_treasury(1.0e7);
                }
                if w.citizens.len() >= people {
                    break;
                }
            }
            let mut gz = Vec::new();
            w.write_ron_gz(&mut gz).expect("save");
            std::fs::write(&args[6], &gz).expect("write");
            println!("wrote {} ({:.1} MB)", args[6], gz.len() as f32 / 1e6);
        }
        // `load <in.ron>`: how long a load takes, by section (with the
        // `profile` feature).
        Some("load") => {
            #[cfg(feature = "profile")]
            let _ = nd_sim::prof::take();
            let t = Instant::now();
            let w = World::read_save(&args[2]).expect("load");
            println!("loaded in {:.2} s: population {}, land {:.1} km across", t.elapsed().as_secs_f32(), w.citizens.len(), w.landscape.land_half() / 500.0);
            #[cfg(feature = "profile")]
            {
                let mut rows: Vec<(&'static str, f64)> = nd_sim::prof::take().into_iter().map(|(k, e)| (k, e.total)).collect();
                rows.sort_by(|a, b| b.1.total_cmp(&a.1));
                for (k, s) in rows.iter().take(16) {
                    println!("    {k:<28} {s:.3} s");
                }
            }
        }
        Some("rings") => {
            let t = Instant::now();
            let mut w = World::read_save(&args[2]).expect("load");
            println!("loaded in {:.2} s: population {}", t.elapsed().as_secs_f32(), w.citizens.len());
            let mut last = 1;
            for ring in args[4..].iter().filter_map(|a| a.parse::<i32>().ok()) {
                w.grant_treasury(1.0e9);
                let mut times: Vec<(f32, (i32, i32))> = Vec::new();
                #[cfg(feature = "profile")]
                let mut slowest: (f32, Vec<(&'static str, f64)>) = (0.0, Vec::new());
                loop {
                    let mut can: Vec<(i32, i32)> = w.landscape.buyable_tiles().into_iter().filter(|t| tile_ring(*t) <= ring).collect();
                    can.sort_by_key(|t| (tile_ring(*t), *t));
                    let Some(&t) = can.first() else { break };
                    #[cfg(feature = "profile")]
                    let _ = nd_sim::prof::take();
                    let t0 = Instant::now();
                    if let Err(e) = w.buy_tile(t) {
                        println!("  tile {t:?}: {e}");
                        break;
                    }
                    // What the game asks of the land right after: the tiles
                    // for sale now (the Buy land window and `tiles`).
                    let _ = w.land_tiles().len();
                    let dt = t0.elapsed().as_secs_f32();
                    #[cfg(feature = "profile")]
                    if dt > slowest.0 {
                        let mut rows: Vec<(&'static str, f64)> = nd_sim::prof::take().into_iter().map(|(k, e)| (k, e.total)).collect();
                        rows.sort_by(|a, b| b.1.total_cmp(&a.1));
                        rows.truncate(14);
                        slowest = (dt, rows);
                    }
                    times.push((dt, t));
                }
                let mut ts: Vec<f32> = times.iter().map(|t| t.0).collect();
                ts.sort_by(f32::total_cmp);
                if !ts.is_empty() {
                    println!("ring {ring}: {} tiles bought; a tile takes {:.2} s at least, {:.2} s median, {:.2} s at most (sim side); all {:.1} s", ts.len(), ts[0], ts[ts.len() / 2], ts[ts.len() - 1], ts.iter().sum::<f32>());
                }
                #[cfg(feature = "profile")]
                for (k, s) in &slowest.1 {
                    println!("    {k:<28} {s:.3} s");
                }
                // A district on each side of the new land, joined by a street.
                for r in [last + 1, ring] {
                    let d = r as f32 * 1200.0;
                    for dir in [Vec2::X, Vec2::NEG_X, Vec2::Y, Vec2::NEG_Y] {
                        let c = dir * d;
                        if r > ring || !w.landscape.owns(c) || (0..9).any(|k| w.landscape.is_water(c + Vec2::new((k % 3 - 1) as f32, (k / 3 - 1) as f32) * 350.0)) {
                            continue;
                        }
                        grid(&mut w, c, 5);
                        w.start_project();
                        let inner = if r <= 3 { 1400.0 } else { d - 1200.0 + 350.0 };
                        w.add_gesture(street(c - dir * 350.0, dir * inner));
                        w.implement();
                    }
                }
                last = ring;
                power(&mut w, 2);
                let (tick1, _) = day(&mut w, &mut m);
                let (tick, worst) = day(&mut w, &mut m);
                let t = Instant::now();
                let mut gz = Vec::new();
                w.write_ron_gz(&mut gz).expect("save");
                let t_save = t.elapsed().as_secs_f32();
                let store = std::path::Path::new(&args[3]).parent().unwrap().join("sites");
                let mut apart = Vec::new();
                w.write_ron_gz_apart(&mut apart, &store).expect("save apart");
                let out = format!("{}_r{ring}.ron", args[3]);
                std::fs::write(&out, &gz).expect("write");
                let t = Instant::now();
                let back = World::read_save(&out).expect("load");
                let t_load = t.elapsed().as_secs_f32();
                println!(
                    "ring {ring}: land {:.1} km across, {} tiles owned; population {} buildings {} lots {} road pieces {}; tick {tick:.2} ms (first day {tick1:.2}) worst {worst:.0} ms; save {:.1} MB in {t_save:.2} s (autosave with the site apart {:.1} MB), load {t_load:.2} s; wrote {out}",
                    w.landscape.land_half() * 2.0 / 1000.0,
                    w.landscape.tiles.len(),
                    w.citizens.len(),
                    w.buildings.len(),
                    w.lots.len(),
                    w.roads.alive_segments().count(),
                    gz.len() as f32 / 1e6,
                    apart.len() as f32 / 1e6
                );
                drop(back);
            }
        }
        // `diff <in.ron> <out prefix> <n>`: buy the next n tiles twice from
        // the same city, once rebuilding from the plan and once the light
        // way, and write both worlds as text when they differ.
        Some("diff") => {
            use std::sync::atomic::Ordering;
            let mut a = World::read_save(&args[2]).expect("load");
            a.grant_treasury(1.0e9);
            let mut b = a.clone();
            for k in 0..args[4].parse::<usize>().unwrap() {
                let mut can = a.landscape.buyable_tiles();
                can.sort_by_key(|t| (tile_ring(*t), *t));
                let Some(&t) = can.first() else { break };
                nd_sim::world::LAND_REBUILD.store(1, Ordering::Relaxed);
                let t0 = Instant::now();
                a.buy_tile(t).expect("buy");
                let full = t0.elapsed().as_secs_f32();
                nd_sim::world::LAND_REBUILD.store(0, Ordering::Relaxed);
                let t0 = Instant::now();
                b.buy_tile(t).expect("buy");
                let light = t0.elapsed().as_secs_f32();
                let (ra, rb) = (a.to_ron().unwrap(), b.to_ron().unwrap());
                println!("tile {t:?} ring {}: full {full:.2} s, as the game decides {light:.2} s, same world: {}", tile_ring(t), ra == rb);
                if ra != rb {
                    std::fs::write(format!("{}_{k}_full.ron", args[3]), &ra).unwrap();
                    std::fs::write(format!("{}_{k}_light.ron", args[3]), &rb).unwrap();
                    b = a.clone();
                }
            }
            // And a day on from each: the same city.
            for _ in 0..1440 {
                a.tick(&mut m);
            }
            let mut m2 = RuleBasedMind::default();
            for _ in 0..1440 {
                b.tick(&mut m2);
            }
            println!("a day on: same world: {} (population {} and {})", a.to_ron().unwrap() == b.to_ron().unwrap(), a.citizens.len(), b.citizens.len());
        }
        _ => println!("see the top of this file"),
    }
}
