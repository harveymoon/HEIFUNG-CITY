//! [r26-backlots] Does cutting plots free of low decks move any lot of a
//! saved city? Loads the save with the cut off (as main) and on, and lists
//! the lots that differ (id, land use, outline, building). Not part of the
//! game. `cargo run --profile fast -p nd_sim --example r26_deck_lots_probe -- <save.ron>`
use std::collections::BTreeMap;
use std::sync::atomic::Ordering;

fn lots(w: &nd_sim::World) -> BTreeMap<String, (String, Vec<(f32, f32)>, bool)> {
    w.lots.iter().map(|(id, l)| (format!("{id:?}"), (format!("{:?}", l.land_use), l.polygon.iter().map(|p| (p.x, p.y)).collect(), l.building.is_some()))).collect()
}

fn main() {
    let path = std::env::args().nth(1).expect("save");
    nd_sim::pillars::DECK_CLIP_OFF.store(true, Ordering::Relaxed);
    let a = nd_sim::World::read_save(&path).expect("load");
    nd_sim::pillars::DECK_CLIP_OFF.store(false, Ordering::Relaxed);
    let b = nd_sim::World::read_save(&path).expect("load");
    let (la, lb) = (lots(&a), lots(&b));
    let under = |w: &nd_sim::World| w.parcels.parcels.iter().filter(|p| p.under_deck).count();
    println!("lots {} -> {}, parcels under a deck {} -> {}, parcels {} -> {}", la.len(), lb.len(), under(&a), under(&b), a.parcels.parcels.len(), b.parcels.parcels.len());
    let reshaped = a.parcels.parcels.iter().zip(b.parcels.parcels.iter()).filter(|(x, y)| x.polygon != y.polygon).count();
    println!("parcels reshaped: {reshaped}");
    let mut moved_built = 0;
    for (id, x) in &la {
        match lb.get(id) {
            None => println!("  gone: {id} {} built {}", x.0, x.2),
            Some(y) if y != x => {
                moved_built += (x.2 || y.2) as usize;
                println!("  changed: {id} {} -> {} built {} -> {} pts {} -> {} first {:?} -> {:?}", x.0, y.0, x.2, y.2, x.1.len(), y.1.len(), x.1.first(), y.1.first());
            }
            _ => {}
        }
    }
    for (id, y) in &lb {
        if !la.contains_key(id) {
            println!("  new: {id} {} built {} at {:?}", y.0, y.2, y.1.first());
        }
    }
    println!("built lots changed: {moved_built}");
}
