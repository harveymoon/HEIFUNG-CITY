//! [r40-parking] Why no parking business opens where drivers circle: every
//! hour, what `maybe_open_parking` would see (circling, demand cells, paid
//! spaces against cars, the spots it tries and the vacant lots near them),
//! and the same for a point of the caller's. Not part of the game.
//!
//! cargo run --profile fast -p nd_sim --features probes --example r40_open_diag -- save.ron hours x y
use nd_minds::{HybridMind, MockBackend};
use nd_sim::market::BusinessKind;
use nd_sim::{Vec2, World};

fn vacant_near(w: &World, at: Vec2, r: f32) -> Vec<String> {
    let mut v: Vec<(f32, String)> = w
        .lots
        .iter()
        .filter(|(_, l)| l.building.is_none() && l.center.distance(at) <= r)
        .map(|(id, l)| (l.center.distance(at), format!("{id:?} {:.0} m {:?} {:.0} m2 value {:.2}", l.center.distance(at), l.land_use, l.area(), w.land_value.at(l.center))))
        .collect();
    v.sort_by(|a, b| a.0.total_cmp(&b.0));
    v.into_iter().take(6).map(|x| x.1).collect()
}

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let hours: u64 = a[2].parse().unwrap();
    let at = Vec2::new(a[3].parse().unwrap(), a[4].parse().unwrap());
    let mut w = World::read_save(&a[1]).expect("load");
    let mut minds = HybridMind::new(Box::new(MockBackend::default()));
    let parking_lots = |w: &World| w.buildings.iter().filter(|(id, b)| b.is_parking() && !w.vehicles.market.is_private(*id)).map(|(_, b)| (w.lots.get(b.lot).map_or(Vec2::ZERO, |l| l.center), b.parking_capacity, b.parking_used, b.parking_peak, b.floors)).collect::<Vec<_>>();
    let near: Vec<_> = parking_lots(&w).into_iter().filter(|l| l.0.distance(at) < 400.0).collect();
    println!("parking businesses within 400 m of ({:.0},{:.0}): {near:?}", at.x, at.y);
    println!("vacant lots within 400 m: {:#?}", vacant_near(&w, at, 400.0));
    for h in 0..hours {
        if h > 0 && hours == 1 { break; }
        for _ in 0..60 {
            w.tick(&mut minds);
            w.drain_events();
        }
        let paid: u32 = parking_lots(&w).iter().map(|l| l.1 as u32).sum();
        let hot = w.vehicles.market.hot_cells(3.0);
        let hotspot = w.concerns.hotspot(nd_sim::concerns::Concern::Parking, w.clock.day(), 3);
        println!(
            "h{h} {:02}:00 circling {} cover {:?}; paid {} cars {}; hotspot {:?}; shortage_at {:?}; hot {:?}; demand here {:.2}; fill here {:?}",
            w.clock.hour(),
            w.economy.parking_street_today,
            w.economy.cover_of(BusinessKind::Parking),
            paid,
            w.vehicles.cars.len(),
            hotspot,
            w.economy.parking_shortage_at,
            hot.iter().take(6).map(|(k, d)| (nd_sim::parking_market::cell_center(*k), *d)).collect::<Vec<_>>(),
            w.vehicles.market.demand_at(at),
            w.parking_fill_near(at, 220.0)
        );
        let vacant: Vec<nd_sim::LotId> = w.lots.iter().filter(|(_, l)| l.building.is_none()).map(|(id, _)| id).collect();
        let cell = nd_sim::parking_market::cell_center(nd_sim::parking_market::cell_of(at));
        let p = w.vehicles.market.pressure(nd_sim::parking_market::cell_of(at));
        let site = w.parking_site_near(cell, &vacant, p >= 9.0);
        let lots_near: Vec<String> = parking_lots(&w).into_iter().filter(|l| l.0.distance(cell) < 300.0).map(|l| format!("({:.0},{:.0}) {}/{} peak {}", l.0.x, l.0.y, l.2, l.1, l.3)).collect();
        println!("   cell {cell:?} pressure {p:.1} fill {:?} site {:?} plan {:?}; lots {lots_near:?}", w.parking_fill_near(cell, 220.0), site.map(|l| (w.lots[l].center, w.lots[l].area())), site.and_then(|l| w.parking_plan(l, p >= 9.0)));
        if h == 0 {
            for (id, l) in w.lots.iter().filter(|(_, l)| l.building.is_none() && l.center.distance(cell) <= 220.0) {
                let near_lot = parking_lots(&w).into_iter().map(|q| q.0.distance(l.center)).fold(f32::MAX, f32::min);
                println!("     vacant {id:?} ({:.0},{:.0}) {:?} {:.0} m2 nearest parking {near_lot:.0} m plan calm {:?} pressed {:?} street {:?}", l.center.x, l.center.y, l.land_use, l.area(), w.parking_plan(id, false), w.parking_plan(id, true), l.car_segment);
                println!("        landlocked {} reserved {:?} rubble {} back_lot {} frozen {} facility {}", l.landlocked, w.estate.reserved.get(&id), w.services.is_rubble(id), w.back_lot_use(id).is_some(), w.district_frozen(id), w.under_facility(l.center));
            }
        }
    }
}
