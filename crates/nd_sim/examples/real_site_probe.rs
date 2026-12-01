//! [r25-site] A city on a real site, headless: load a site file, start a
//! city on it, lay the demo district, run some days and print the numbers
//! (load time, save size, tick time, population, trips, anything standing
//! in the water). Not part of the game.
//! `cargo run --profile fast -p nd_sim --example real_site_probe -- <site.hfsite> [days] [east,north] [scale] [out.ron]`

use nd_minds::RuleBasedMind;
use nd_sim::citizens::TripMode;
use nd_sim::landscape::{Landscape, SiteStart};
use nd_sim::{Vec2, World, WorldConfig};
use std::time::Instant;

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let days: u64 = args.get(2).and_then(|s| s.parse().ok()).unwrap_or(1);
    let offset: Vec<f32> = args.get(3).map(|s| s.split(',').filter_map(|v| v.parse().ok()).collect()).unwrap_or_default();
    let scale: f32 = args.get(4).and_then(|s| s.parse().ok()).unwrap_or(1.0);
    let bytes = std::fs::read(&args[1]).expect("site file");
    let start = SiteStart { offset: if offset.len() == 2 { [offset[0], offset[1]] } else { [0.0, 0.0] }, vertical_scale: scale, ..SiteStart::default() };
    let t = Instant::now();
    let land = match Landscape::from_site(&bytes, &start) {
        Ok(l) => l,
        Err(e) => {
            println!("cannot start: {e}");
            return;
        }
    };
    let t_land = t.elapsed().as_secs_f32();
    let site = land.site_ground().unwrap().clone();
    println!("site {} ({} m, {}), offset {:?}, file {} bytes, landscape in {:.2} s", site.label, site.size_m, site.koppen, site.offset, bytes.len(), t_land);
    println!("  climate {:?}, {} rivers ({} streams), {} lakes, sea {:?}", land.params.climate, land.rivers.len(), land.rivers.iter().filter(|r| r.stream).count(), land.lakes.len(), land.sea.as_ref().map(|s| (s.islands.len(), s.coast.len(), s.more_coasts.len(), s.outward)));
    for n in &site.notes {
        println!("  note: {n}");
    }
    // The start map in characters: north up, east right (north is -y).
    for j in 0..36 {
        let row: String = (0..72)
            .map(|i| {
                let p = Vec2::new(-1800.0 + (i as f32 + 0.5) * 50.0, -1800.0 + (j as f32 + 0.5) * 100.0);
                match land.water_at(p) {
                    Some(w) => match w.kind {
                        nd_sim::landscape::WaterKind::Sea => '~',
                        nd_sim::landscape::WaterKind::Lake => 'o',
                        _ => '=',
                    },
                    None => {
                        let h = land.height(p);
                        if h < 5.0 { '.' } else if h < 20.0 { ':' } else if h < 60.0 { '+' } else if h < 150.0 { '#' } else { '^' }
                    }
                }
            })
            .collect();
        println!("  {row}");
    }
    let t = Instant::now();
    let mut w = World::new_on_site(WorldConfig::default(), land);
    println!("world in {:.2} s", t.elapsed().as_secs_f32());
    for n in w.landscape.site_ground().unwrap().notes.iter().filter(|n| n.starts_with("connections")) {
        println!("  note: {n}");
    }
    let (entries, exits) = w.highway_ends();
    println!("  highway ends: {} in, {} out; rail leaf nodes {}; segments {} (bridges {})", entries.len(), exits.len(), w.roads.rail_leaf_nodes().len(), w.roads.alive_segments().count(), w.roads.alive_segments().filter(|(_, s)| s.bridge).count());
    nd_sim::scenarios::demo_district(&mut w);
    println!("  demo district: {} lots, way in {}", w.lots.len(), w.has_way_in());
    let mut m = RuleBasedMind::default();
    for d in 1..=days {
        let t0 = Instant::now();
        let mut worst = 0.0f32;
        for _ in 0..1440 {
            let t1 = Instant::now();
            w.tick(&mut m);
            worst = worst.max(t1.elapsed().as_secs_f32() * 1000.0);
        }
        let s = &w.vehicles.stats;
        let y = |t: TripMode| s.trips_yesterday[t.index()];
        let wet_buildings = w.buildings.values().filter(|b| w.lots.get(b.lot).is_some_and(|l| w.landscape.is_water(l.center))).count();
        let wet_cars = w.traffic.cars.values().filter(|c| w.landscape.is_water(c.pos) && !w.roads.nearest_where(c.pos, |s| s.bridge).is_some_and(|(_, _, q)| q.distance(c.pos) < 12.0)).count();
        let steep = w.buildings.values().filter(|b| w.lots.get(b.lot).is_some_and(|l| w.landscape.slope_over(&l.polygon) > nd_sim::landscape::MAX_TERRACE_SLOPE)).count();
        println!(
            "day {d}: population {} buildings {} treasury {:.0} trips car {} bus {} walk {} bike {} | on road {} through {} ships {} | in water: buildings {wet_buildings} cars {wet_cars}; on cliffs: {steep} | tick mean {:.2} ms worst {:.0} ms",
            w.citizens.len(),
            w.buildings.len(),
            w.economy.treasury,
            y(TripMode::Car),
            y(TripMode::Bus),
            y(TripMode::Walk),
            y(TripMode::Bike),
            w.traffic.cars.len(),
            w.through_cars(),
            w.ports.ships.len(),
            t0.elapsed().as_secs_f32() * 1000.0 / 1440.0,
            worst
        );
    }
    // Save, load, same ground.
    let t = Instant::now();
    let mut gz = Vec::new();
    w.write_ron_gz(&mut gz).expect("save");
    let t_save = t.elapsed().as_secs_f32();
    let t = Instant::now();
    let back = World::from_save_bytes(&gz).expect("load");
    let t_load = t.elapsed().as_secs_f32();
    let mut same = true;
    for k in 0..40_000u32 {
        let p = Vec2::new((nd_sim::hash::mix(k as u64, 1) % 12_000) as f32 - 6000.0, (nd_sim::hash::mix(k as u64, 2) % 12_000) as f32 - 6000.0);
        same &= w.landscape.height(p).to_bits() == back.landscape.height(p).to_bits() && w.landscape.water_distance(p).to_bits() == back.landscape.water_distance(p).to_bits();
    }
    println!("save {:.2} MB in {:.2} s, load in {:.2} s, same ground at 40,000 points: {same}", gz.len() as f32 / 1e6, t_save, t_load);
    if let Some(out) = args.get(5) {
        std::fs::write(out, &gz).expect("write");
        println!("wrote {out}");
    }
}
