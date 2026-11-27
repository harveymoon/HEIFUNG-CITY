//! [r18-parking] Can a building in this city have a back-lot car park (and
//! an alley) without taking anyone else's building? Tries `buy_back_lot`
//! on every building with a plot it could take, plots behind first (each
//! alley is tried on a copy of the city first: `cut_alley`), and stops at
//! the first car park with an alley (or after `max` tries). Writes the city
//! with it, for a screenshot. A demonstration on a copy, not the sim's own
//! pace (the sim buys only for buildings whose people keep missing).
//!
//! cargo run --profile fast -p nd_sim --example r18_backlot_demo -- save.ron out.ron [max]

use nd_sim::World;

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let src = args.get(1).expect("save path");
    let out = args.get(2).expect("out path");
    let max: usize = args.get(3).and_then(|s| s.parse().ok()).unwrap_or(40);
    let mut w = World::read_save(src).expect("load");
    let mut cands: Vec<(bool, nd_sim::BuildingId)> = w
        .buildings
        .iter()
        .filter(|(id, b)| b.operating() && !b.is_parking() && (b.business.is_some() || b.homes > 0) && w.simple_plot(*id))
        .filter_map(|(id, _)| w.back_lot_for(id).map(|l| (!w.lots[l].landlocked, id)))
        .collect();
    cands.sort();
    println!("{} buildings could take a plot ({} of them a plot behind)", cands.len(), cands.iter().filter(|c| !c.0).count());
    let mut tries = 0;
    for (_, bid) in cands {
        if tries >= max {
            break;
        }
        if !w.buildings.contains_key(bid) {
            continue;
        }
        tries += 1;
        // A demonstration: the business can pay (most on this save could not).
        if let Some(z) = w.buildings[bid].business.as_mut() {
            z.money = z.money.max(20_000.0);
        }
        let before = w.vehicles.market.stats.alleys_refused_total;
        let name = w.buildings[bid].name.clone();
        let at = w.building_lot(bid).map(|l| l.center).unwrap_or_default();
        match w.buy_back_lot(bid) {
            Some(p) => {
                let pc = w.building_lot(p).map(|l| l.center).unwrap_or_default();
                println!("try {tries}: {name} ({:?}) at ({:.0},{:.0}) bought a car park {:?} at ({:.0},{:.0}), {} spaces; alleys cut {}", bid, at.x, at.y, p, pc.x, pc.y, w.buildings[p].parking_capacity, w.vehicles.market.stats.alleys_total);
                if w.vehicles.market.stats.alleys_total > 0 {
                    break;
                }
            }
            None => println!("try {tries}: {name} at ({:.0},{:.0}): none{}", at.x, at.y, if w.vehicles.market.stats.alleys_refused_total > before { " (the alley would take other buildings)" } else { "" }),
        }
    }
    let f = std::fs::File::create(out).expect("out file");
    w.write_ron_gz(std::io::BufWriter::new(f)).expect("saved");
    println!("saved {out}: back lots {} (on bought-out plots {}) alleys {} refused {}", w.vehicles.market.stats.back_lots_total, w.vehicles.market.stats.plots_bought_out_total, w.vehicles.market.stats.alleys_total, w.vehicles.market.stats.alleys_refused_total);
}
