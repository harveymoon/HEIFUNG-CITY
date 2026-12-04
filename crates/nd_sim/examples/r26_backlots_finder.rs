//! [r26-backlots] Where to point the camera: in a saved city, the back
//! plots in each use (plot centre, its owner, the owner's centre and
//! storeys), the farms over most plots, the towers whose site holds
//! backland, and the built lots on plots cut free of a low deck. Not part
//! of the game. `cargo run --profile fast -p nd_sim --example r26_backlots_finder -- <save.ron>`
use nd_sim::estate::BackUse;
use std::sync::atomic::Ordering;

fn main() {
    let path = std::env::args().nth(1).expect("save");
    let w = nd_sim::World::read_save(&path).expect("load");
    for u in BackUse::ALL {
        let mut v: Vec<_> = w.estate.backlots.iter().filter(|(_, r)| r.use_ == u).collect();
        v.sort_by_key(|(_, r)| std::cmp::Reverse((r.floors, r.homes + r.beds + r.spaces)));
        println!("== {} ({})", u.label(), v.len());
        for (lid, r) in v.iter().take(6) {
            let (Some(l), Some(b)) = (w.lots.get(**lid), w.buildings.get(r.by)) else { continue };
            let oc = w.lots.get(b.lot).map(|x| x.center).unwrap_or_default();
            let kind = b.business.as_ref().map_or("homes", |z| z.kind.label());
            println!("  plot {lid:?} at ({:.0}, {:.0}) {:.0} m2 | {} '{}' {kind} {} floors tier {:?} at ({:.0}, {:.0}) | floors {} homes {} beds {} spaces {}", l.center.x, l.center.y, l.area(), format!("{:?}", r.by), b.name, b.floors, b.tier, oc.x, oc.y, r.floors, r.homes, r.beds, r.spaces);
        }
    }
    use nd_sim::BusinessKind as K;
    let mut farms: Vec<_> = w.buildings.iter().filter(|(_, b)| b.business.as_ref().is_some_and(|z| matches!(z.kind, K::GrainFarm | K::Dairy | K::CowFarm | K::ChickenFarm | K::Feedlot))).map(|(id, b)| (b.plot.lots(b.lot).len(), id, b)).collect();
    farms.sort_by_key(|f| std::cmp::Reverse(f.0));
    println!("== farms by plots");
    for (n, id, b) in farms.iter().take(5) {
        let back = b.plot.lots(b.lot).iter().filter(|l| w.lots.get(**l).is_some_and(|x| x.landlocked)).count();
        let c = w.lots.get(b.lot).map(|x| x.center).unwrap_or_default();
        println!("  {id:?} '{}' {} on {n} plots ({back} backland) at ({:.0}, {:.0})", b.name, b.business.as_ref().unwrap().kind.label(), c.x, c.y);
    }
    println!("== towers and big works with backland in their site");
    for (id, b) in w.buildings.iter() {
        let lots = b.plot.lots(b.lot);
        let back = lots.iter().filter(|l| w.lots.get(**l).is_some_and(|x| x.landlocked)).count();
        let big = b.plot.tower.is_some() || (b.land_use == nd_sim::LandUse::Industrial && lots.len() >= 4);
        if big && back > 0 {
            let c = w.lots.get(b.lot).map(|x| x.center).unwrap_or_default();
            println!("  {id:?} '{}' tower {} floors {} on {} plots ({back} backland) at ({:.0}, {:.0})", b.name, b.plot.tower.is_some(), b.floors, lots.len(), c.x, c.y);
        }
    }
    // Parcels cut free of a low deck: under_deck with the cut off, not with it.
    nd_sim::pillars::DECK_CLIP_OFF.store(true, Ordering::Relaxed);
    let off = nd_sim::World::read_save(&path).expect("load");
    nd_sim::pillars::DECK_CLIP_OFF.store(false, Ordering::Relaxed);
    println!("== lots on plots cut free of a low deck");
    for (a, b) in off.parcels.parcels.iter().zip(w.parcels.parcels.iter()) {
        if !(a.under_deck && !b.under_deck) {
            continue;
        }
        for (lid, l) in w.lots.iter() {
            if nd_sim::geom::point_in_polygon(l.center, &b.polygon) {
                let what = l.building.and_then(|x| w.buildings.get(x)).map_or("empty".to_string(), |x| format!("'{}' {} floors", x.name, x.floors));
                println!("  lot {lid:?} at ({:.0}, {:.0}) {:?} {what} | parcel {:.0} -> {:.0} m2", l.center.x, l.center.y, l.land_use, nd_sim::geom::polygon_area(&a.polygon).abs(), nd_sim::geom::polygon_area(&b.polygon).abs());
            }
        }
    }
}
