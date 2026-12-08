//! [r26-backlots] Why the farms of a saved city do not spread: each farm's
//! first failing gate of `World::site_wants_land` / `grow_site_in_place`.
//! Not part of the game. `cargo run --profile fast -p nd_sim --example r26_farm_gates -- <save.ron>`
use std::collections::BTreeMap;

fn main() {
    let path = std::env::args().nth(1).expect("save");
    let mut w = nd_sim::World::read_save(&path).expect("load");
    let mut tries: Vec<nd_sim::BuildingId> = Vec::new();
    let mut why: BTreeMap<String, u32> = BTreeMap::new();
    for (bid, b) in w.buildings.iter() {
        let Some(z) = &b.business() else { continue };
        if !nd_sim::estate::is_farm(z.kind) {
            continue;
        }
        let week = z.books.iter().rev().take(7).fold((0.0f32, 0.0f32), |(r, s), d| (r + d.revenue as f32, s + d.spend as f32));
        let k = if !w.grows_over_land(bid) {
            "does not grow over land".to_string()
        } else if w.works_barred(bid) {
            "works barred here".to_string()
        } else if z.closed || !b.operating() || b.is_derelict() {
            "closed / not operating / run down".to_string()
        } else if z.days_open < 7 || z.books.len() < 3 {
            "too new".to_string()
        } else if b.jobs > 0 && b.staffing() < 0.6 {
            "staffing under 60%".to_string()
        } else if week.0 < week.1 {
            "lost money over the week".to_string()
        } else if w.economy.cover_of(z.kind).is_some_and(|c| c < 1.0) {
            "market cover under 1".to_string()
        } else if z.money < 400.0 {
            "under $400".to_string()
        } else if b.plot.lots(b.lot).len() >= nd_sim::estate::site_cap(z.kind) {
            "at its cap".to_string()
        } else {
            let ours = b.plot.lots(b.lot);
            let mine: Vec<&nd_sim::zoning::Lot> = ours.iter().filter_map(|l| w.lots.get(*l)).collect();
            let next: Vec<(nd_sim::LotId, &nd_sim::zoning::Lot)> = w.lots.iter().filter(|(id, m)| !ours.contains(id) && mine.iter().any(|o| nd_sim::estate::lots_touch(o, m))).collect();
            let empty = next.iter().filter(|(_, m)| m.building.is_none()).count();
            let back = next.iter().filter(|(_, m)| m.building.is_none() && m.landlocked).count();
            let same_use = next.iter().filter(|(_, m)| m.building.is_none() && m.land_use == mine[0].land_use).count();
            println!("  farm {bid:?} '{}' plots {} money {:.0} touching {} empty {empty} (backland {back}, same zoning {same_use}) zoned {:?}", b.name, ours.len(), z.money, next.len(), mine[0].land_use);
            for (nid, m) in next.iter().filter(|(_, m)| m.building.is_none() && m.land_use == mine[0].land_use) {
                let merged = nd_sim::estate::merged_lot_within(mine[0], &[*m], nd_sim::estate::SITE_HULL_SLACK).is_some();
                let merged3 = nd_sim::estate::merged_lot_within(mine[0], &[*m], 3.0).is_some();
                let polys = vec![mine[0].polygon.clone(), m.polygon.clone()];
                let area: f32 = polys.iter().map(|p| nd_sim::geom::polygon_area(p).abs()).sum();
                let joined = nd_sim::zoning::joined_outline(&polys).map_or(0.0, |u| nd_sim::geom::polygon_area(&u).abs() / area);
                println!("    next {nid:?} landlocked {} area {:.0} merged(1.4) {merged} merged(3) {merged3} joined {joined:.2} deposit {:.0} trade_ok {} under_deck {} reserved {} back_use {} rezoned {} rubble {} facility {} dist {:.0} pending {}", m.landlocked, m.area(), w.land_price(*nid) * 0.1 + 200.0, w.trade_allowed(*nid, z.kind), w.under_a_deck(*nid), w.estate.reserved.contains_key(nid), w.back_lot_use(*nid).is_some(), w.estate.rezoned.contains_key(nid), w.services.is_rubble(*nid), w.under_facility(m.center), m.center.distance(mine[0].center), b.plot.pending_lots.len());
            }
            tries.push(bid);
            "passes the books (plots next to it / shape / deposit decide)".to_string()
        };
        *why.entry(k).or_default() += 1;
    }
    // Would each of those grow now (the day's chance aside)?
    for bid in tries {
        let before = w.buildings[bid].plot.lots(w.buildings[bid].lot).len();
        let ok = w.grow_site_in_place(bid);
        println!("  try {bid:?}: grew {ok} plots {before} -> {}", w.buildings[bid].plot.lots(w.buildings[bid].lot).len() + w.buildings[bid].plot.pending_lots.len());
    }
    for (k, n) in why {
        println!("  farms: {n:3} {k}");
    }
}
