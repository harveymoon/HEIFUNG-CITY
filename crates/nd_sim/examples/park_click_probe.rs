//! [r19-nature] Park lots on a save: which have a park building, which a
//! click could reach (over touching park plots to one with a building, as
//! the Inspect tool does), and how far each is levelled off its hillside.
//! Not part of the game.
//!
//! cargo run --profile fast -p nd_sim --example park_click_probe -- <save.ron>
use glam::Vec2;
use nd_sim::zoning::point_in_polygon;
use nd_sim::{LandUse, LotId, World};

fn edge_distance(p: Vec2, poly: &[Vec2]) -> f32 {
    nd_sim::geom::distance_to_outline(p, poly)
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let w = World::read_save(&args[1]).expect("load");
    let parks: Vec<(LotId, &nd_sim::Lot)> = w.lots.iter().filter(|(_, l)| l.land_use == LandUse::Park && l.polygon.len() >= 3).collect();
    let touch = |a: &nd_sim::Lot, b: &nd_sim::Lot| a.polygon.iter().any(|&p| edge_distance(p, &b.polygon) < 1.0) || b.polygon.iter().any(|&p| edge_distance(p, &a.polygon) < 1.0);
    let mut unpickable = 0;
    for &(id, l) in &parks {
        let own = l.building.filter(|b| w.buildings.get(*b).is_some_and(|x| x.land_use == LandUse::Park));
        // The Inspect tool's walk over touching park plots.
        let mut seen = vec![id];
        let mut queue = std::collections::VecDeque::from([id]);
        let mut found = None;
        while let Some(x) = queue.pop_front() {
            let lot = &w.lots[x];
            if let Some(b) = lot.building.filter(|b| w.buildings.get(*b).is_some_and(|x| x.land_use == LandUse::Park)) {
                found = Some(b);
                break;
            }
            for &(o, ol) in &parks {
                if !seen.contains(&o) && touch(lot, ol) {
                    seen.push(o);
                    queue.push_back(o);
                }
            }
        }
        let n = l.polygon.len();
        let pts: Vec<Vec2> = (0..n).flat_map(|k| [l.polygon[k], l.polygon[k].lerp(l.polygon[(k + 1) % n], 0.5)]).chain(std::iter::once(l.center)).collect();
        let (lo, hi) = pts.iter().map(|p| w.landscape.height(*p)).fold((f32::MAX, f32::MIN), |(a, b), h| (a.min(h), b.max(h)));
        let pad = w.lot_pad(id);
        let terraced = nd_sim::landscape::walled_terrace(&w.landscape, l, pad);
        let key = w.park_key(id);
        let key_b = w.lots.get(key).and_then(|k| k.building);
        let state = w.parks.parks.iter().find(|(_, s)| s.lots.contains(&id)).map(|(b, _)| *b);
        let pick = own.or(found);
        if pick.is_none() {
            unpickable += 1;
        }
        let bld = l.building.and_then(|b| w.buildings.get(b));
        println!(
            "lot {:?} at ({:.1},{:.1}) area {:.0} bld {:?} lu {:?} constr {} landlocked {} beach {} key {:?} key_bld {:?} state {:?} click->{:?} relief {:.1} (lo {:.1} hi {:.1}) pad {:.1} terraced {} inside_any_building_lot {}",
            id,
            l.center.x,
            l.center.y,
            l.area(),
            l.building,
            bld.map(|b| b.land_use),
            bld.is_some_and(|b| b.construction.is_some()),
            l.landlocked,
            l.shore.beach,
            key,
            key_b,
            state,
            pick,
            hi - lo,
            lo,
            hi,
            pad,
            terraced,
            w.lots.iter().any(|(o, ol)| o != id && ol.building.is_some() && point_in_polygon(l.center, &ol.polygon)),
        );
    }
    println!("{} park lots, {} a click on would pick nothing", parks.len(), unpickable);
}
