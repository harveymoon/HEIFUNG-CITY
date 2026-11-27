//! [r18-parking] Where to look on a save: each back-lot car park (its
//! owner, spaces, the alley's points), the parking businesses on the
//! dearest ground (fee, spaces, garage or lot), and the hottest demand cells.
//!
//! cargo run --profile fast -p nd_sim --example r18_parking_find -- save.ron

use nd_sim::World;

fn main() {
    let src = std::env::args().nth(1).expect("save path");
    let w = World::read_save(&src).expect("load");
    println!("day {} {:02}:{:02}", w.clock.day(), w.clock.hour(), w.clock.minute_of_day() % 60);
    let m = &w.vehicles.market;
    for (park, owner) in &m.serves {
        let (Some(p), Some(o)) = (w.buildings.get(*park), w.buildings.get(*owner)) else { continue };
        let pc = w.lots.get(p.lot).map(|l| l.center).unwrap_or_default();
        let oc = w.lots.get(o.lot).map(|l| l.center).unwrap_or_default();
        println!("  owner plot: form {:?} extra {} megablock {} tower {} floors {} jobs {} homes {} units {} construction {} tenant {}", o.plot.form, o.plot.extra_lots.len(), o.plot.megablock.is_some(), o.plot.tower.is_some(), o.floors, o.jobs, o.homes, o.units.len(), o.construction.is_some(), o.is_tenant());
        println!("car park {:?} '{}' at ({:.0},{:.0}) {}/{} spaces | owner {:?} '{}' at ({:.0},{:.0}) homes {} kind {:?}", park, p.name, pc.x, pc.y, p.parking_used, p.parking_capacity, owner, o.name, oc.x, oc.y, o.homes, o.business.as_ref().map(|z| z.kind));
    }
    for (g, owner) in &m.alleys {
        if let Some(nd_sim::Gesture::Road { points, .. }) = w.master.gestures.get(&nd_sim::plan::GestureId(*g)) {
            let o = w.buildings.get(*owner);
            println!("alley gesture {g} for {:?} ({:?}): {:?}", owner, o.map(|b| (b.name.clone(), b.plot.form, b.construction.is_some())), points);
        }
    }
    let mut paid: Vec<_> = w
        .buildings
        .iter()
        .filter(|(id, b)| b.is_parking() && !m.is_private(*id) && !b.city_parking)
        .filter_map(|(id, b)| w.lots.get(b.lot).map(|l| (w.land_value.at(l.center), id, b, l.center)))
        .collect();
    paid.sort_by(|a, b| b.0.total_cmp(&a.0));
    for (v, id, b, c) in paid.iter().take(8) {
        println!("paid {:?} '{}' land {:.2} at ({:.0},{:.0}) fee {:.1} {}/{} floors {} built {}", id, b.name, v, c.x, c.y, b.parking_price, b.parking_used, b.parking_capacity, b.floors, b.built_tick);
    }
    for (k, d) in m.hot_cells(3.0).iter().take(6) {
        let c = nd_sim::parking_market::cell_center(*k);
        println!("hot cell ({:.0},{:.0}) {:.1} misses a day", c.x, c.y, d);
    }
}
