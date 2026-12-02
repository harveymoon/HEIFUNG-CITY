//! [r25-dense] Where to look in a save: the buildings with split flats,
//! rooftop storeys, the holdouts and their towers, the league towers, and
//! the cheap blocks of the Walled Quarter and the Shantytown that stacked
//! up; with the land market's density counters. For the camera.
//! `cargo run --profile fast -p nd_sim --example dense_find -- <save.ron>`

use nd_sim::{LandUse, World};

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let w = World::from_save_bytes(&std::fs::read(&args[1]).unwrap()).expect("load");
    let s = &w.estate.stats;
    println!("day {}: split {} joined {} rooftops {} stacked up {} held for homes {} holdouts {} sold {} air rights plots {}", w.clock.day(), s.splits_total, s.unsplits_total, s.rooftops_total, s.stacks_grown_total, s.held_for_homes_total, s.holdouts_total, s.holdouts_sold_total, s.air_rights_plots_total);
    // [r25-dense fix pass] The land market's calibration (docs/redevelopment_pressure.md):
    // the buildings under pressure now and the sales a game day their rates add up to,
    // against what was sold (redev_sales_total, from the land market alone; densifying
    // developers' buy-outs and assemblies are in buyouts_total and assemblies_total).
    let cases = w.redev_cases();
    let per_day: f32 = cases.iter().map(|(_, c)| c.rate_per_day()).sum();
    let homes_cases = cases.iter().filter(|(b, _)| w.buildings[*b].land_use == LandUse::Residential).count();
    println!("land market: {} buildings under pressure ({homes_cases} blocks of homes), their rates add up to {per_day:.2} sales a game day ({:.1} a 30-day run); sold so far {} (offers {}, held {}), buy-outs {} (assemblies {}), business rebuilds {}", cases.len(), per_day * 30.0, s.redev_sales_total, s.redev_offers_total, s.redev_held_total, s.buyouts_total, s.assemblies_total, s.business_rebuilds_total);
    println!("holdout premiums paid {:.0}, air rights paid {:.0}, box homes reclad {}", s.holdout_premiums_paid, s.air_rights_paid, s.box_homes_reclad_total);
    // Homes by tier (standing), sites going up, homes of real boxes.
    let (mut by_tier, mut sites, mut site_floors) = ([0u32; 3], 0u32, 0u32);
    let mut prime = 0u32;
    for b in w.buildings.values().filter(|b| b.land_use == LandUse::Residential) {
        if b.construction.is_some() {
            sites += 1;
            site_floors += b.floors as u32;
        } else if b.operating() {
            by_tier[b.tier.index()] += b.homes as u32;
        }
        prime += b.prime_site as u32;
    }
    println!("homes Low/Mid/High {by_tier:?}; residential sites {sites} ({site_floors} floors); box homes {}; no-slum-look flags {prime}", w.containers.homes.len());
    let pos = |id| w.buildings.get(id).and_then(|b| w.lots.get(b.lot)).map(|l| l.center).unwrap_or_default();
    for (id, b) in w.buildings.iter() {
        let p = pos(id);
        if let Some(t) = &b.plot.tower {
            let site: f32 = std::iter::once(b.lot).chain(b.plot.extra_lots.iter().copied()).chain(b.plot.pending_lots.iter().copied()).filter_map(|l| w.lots.get(l)).map(|l| l.area()).sum();
            println!("tower {:?} '{}' {:.0} m at ({:.0}, {:.0}), site {:.0} m2 (carries {:.0} m), started day {}", id, b.name, t.height, p.x, p.y, site, nd_sim::towers::height_for_site(site), t.started_day + 1);
        }
        if b.land_use == LandUse::Residential && (b.split > 0 || b.rooftop > 0) {
            let blk = w.lot_block(b.lot).map(|d| format!("{:.0}/ha low {:.0}% full {:.0}%", d.per_ha, d.low_share * 100.0, d.low_full * 100.0)).unwrap_or_default();
            println!("split {:?} '{}' {:?} {} fl split {} rooftop {} homes {} hh {} rent {:.1} at ({:.0}, {:.0}) look {:?} block {blk}", id, b.name, b.tier, b.floors, b.split, b.rooftop, b.homes, b.households.len(), b.rent, p.x, p.y, b.look);
        }
    }
    for (h, x) in &w.estate.holdouts {
        let p = pos(*h);
        println!("holdout {:?} '{}' by tower '{}' at ({:.0}, {:.0}), sells day {}", h, w.buildings[*h].name, w.buildings.get(x.tower).map_or("?", |t| t.name.as_str()), p.x, p.y, x.sell_day + 1);
    }
    // [r25-dense fix pass] With the save it started from: the blocks that stacked up in
    // place (same building, same build day, more floors), for the camera.
    if let Some(before) = args.get(2).map(|p| World::from_save_bytes(&std::fs::read(p).unwrap()).expect("load before")) {
        for (id, b) in w.buildings.iter() {
            let Some(o) = before.buildings.get(id).filter(|o| o.built_tick == b.built_tick && o.lot == b.lot && o.land_use == LandUse::Residential) else { continue };
            if b.floors > o.floors {
                let p = pos(id);
                println!("grew {:?} '{}' {:?} {} -> {} fl (rooftop {}, split {}) homes {} -> {} at ({:.0}, {:.0}) look {:?}", id, b.name, b.tier, o.floors, b.floors, b.rooftop, b.split, o.homes, b.homes, p.x, p.y, b.look);
            }
        }
    }
    let mut d: Vec<(f32, String)> = w.estate.pressure.blocks.iter().enumerate().filter(|(_, c)| c[0] > 0).map(|(i, c)| {
        let b = nd_sim::estate::BlockDensity::from_cell(c);
        let p = w.estate.pressure.cell_center(i);
        (b.per_ha, format!("{:.0}/ha low {:.0}% full {:.0}% at ({:.0}, {:.0})", b.per_ha, b.low_share * 100.0, b.low_full * 100.0, p.x, p.y))
    }).collect();
    d.sort_by(|a, b| b.0.total_cmp(&a.0));
    let dense = d.iter().filter(|x| x.0 >= nd_sim::estate::DENSE_PER_HA).count();
    println!("lived-in blocks {}, dense {dense}; densest:", d.len());
    for x in d.iter().take(8) {
        println!("  {}", x.1);
    }
}
