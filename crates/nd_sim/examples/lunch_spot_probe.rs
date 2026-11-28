//! [r19-feat2] Probe for where lunch-goers stand: runs a save through the
//! lunch hours and, for each worker on a lunch break at a shop (`Visiting`
//! with no building), prints the lot their spot falls in (the shop's, their
//! workplace's, another) and the distance to the shop's entrance. Also
//! counts spots that share a point. Not part of the game.
//!
//! `lunch_spot_probe <save.ron> [list=20]`
use nd_minds::{HybridMind, MockBackend};
use nd_sim::citizens::Activity;
use nd_sim::geom::point_in_polygon;
use nd_sim::World;
use std::collections::{BTreeMap, BTreeSet};

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let path = args.get(1).expect("save path");
    let list: usize = args.get(2).and_then(|s| s.parse().ok()).unwrap_or(20);
    let text = std::fs::read(path).expect("read save");
    let mut w = World::from_save_bytes(&text).expect("load");
    let mut minds = HybridMind::new(Box::new(MockBackend::default()));
    println!("loaded: day {} {} pop {}", w.clock.day(), w.clock.format_hhmm(), w.citizens.len());
    // To 10:55 of this day or the next.
    while !(w.clock.hour() == 10 && w.clock.format_hhmm().ends_with("55")) {
        w.tick(&mut minds);
    }
    let mut seen: BTreeSet<nd_sim::CitizenId> = BTreeSet::new();
    let (mut n, mut on_shop, mut on_work, mut on_other, mut on_none) = (0usize, 0usize, 0usize, 0usize, 0usize);
    let mut shown = 0usize;
    let mut stacked = 0usize;
    let mut dists: Vec<f32> = Vec::new();
    while w.clock.hour() < 15 {
        w.tick(&mut minds);
        let mut points: BTreeMap<(i64, i64), usize> = BTreeMap::new();
        for &(cid, shop) in w.economy.market.lunch_out.iter() {
            let Some(c) = w.citizens.get(cid) else { continue };
            if !matches!(c.activity, Activity::Visiting(b) if b == shop) || c.inside.is_some() {
                continue;
            }
            *points.entry(((c.pos.x * 10.0) as i64, (c.pos.y * 10.0) as i64)).or_default() += 1;
            if !seen.insert(cid) {
                continue;
            }
            n += 1;
            let shop_lot = w.buildings.get(shop).map(|b| b.lot);
            let work_lot = c.work.and_then(|wk| w.buildings.get(wk)).map(|b| b.lot);
            let inlot = w.lots.iter().find(|(_, l)| point_in_polygon(c.pos, &l.polygon)).map(|(id, _)| id);
            let tag = match inlot {
                Some(l) if Some(l) == shop_lot => {
                    on_shop += 1;
                    "shop"
                }
                Some(l) if Some(l) == work_lot => {
                    on_work += 1;
                    "WORK"
                }
                Some(_) => {
                    on_other += 1;
                    "other"
                }
                None => {
                    on_none += 1;
                    "street"
                }
            };
            let e = w.building_entrance(shop).unwrap_or_default();
            let ctr = shop_lot.and_then(|l| w.lots.get(l)).map(|l| l.center).unwrap_or_default();
            let d = c.pos.distance(e);
            dists.push(d);
            if shown < list {
                shown += 1;
                let sname = w.buildings.get(shop).map(|b| b.name.clone()).unwrap_or_default();
                let wname = c.work.and_then(|wk| w.buildings.get(wk)).map(|b| b.name.clone()).unwrap_or_default();
                println!(
                    "{} {:?} {} at {} (work {}): pos ({:.1},{:.1}) shop door ({:.1},{:.1}) centre ({:.1},{:.1}) d_door {:.1} m, d_centre {:.1} m -> in {}",
                    w.clock.format_hhmm(), cid, c.name, sname, wname, c.pos.x, c.pos.y, e.x, e.y, ctr.x, ctr.y, d, c.pos.distance(ctr), tag
                );
            }
        }
        stacked += points.values().filter(|&&k| k > 1).map(|k| k - 1).sum::<usize>();
    }
    dists.sort_by(|a, b| a.total_cmp(b));
    let med = dists.get(dists.len() / 2).copied().unwrap_or(0.0);
    println!("lunch-goers seen at a shop: {n}; spot in shop lot {on_shop}, in own workplace lot {on_work}, other lot {on_other}, street {on_none}; median d_door {med:.1} m; stacked person-ticks {stacked}");
}
