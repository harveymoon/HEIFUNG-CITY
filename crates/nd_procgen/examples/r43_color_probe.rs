//! [r43-color] Buildings that come back in another style or coat after a
//! day's play, a save and a load. Not part of the game.
use nd_procgen::{BuildingRules, StyleBook};
use nd_sim::World;

fn main() {
    let rules: BuildingRules = std::env::args().nth(1).and_then(|p| std::fs::read_to_string(p).ok()).and_then(|t| ron::from_str(&t).ok()).unwrap_or_default();
    for path in std::env::args().skip(2) {
        let mut w = World::read_save(&path).expect("load");
        let mut book = StyleBook::default();
        book.refresh(&w, &rules);
        let mut mind = nd_sim::mind::IdleMind;
        for t in 0..1440 {
            w.tick(&mut mind);
            w.drain_events();
            if t % 10 == 9 {
                book.refresh(&w, &rules);
            }
        }
        book.refresh(&w, &rules);
        let text = w.to_save_ron().unwrap();
        let line = text.lines().find(|l| l.trim_start().starts_with("paintwork:")).map_or(0, str::len);
        let loaded = World::from_ron(&text).unwrap();
        let count = |l: &World| {
            let mut f = StyleBook::default();
            f.refresh(l, &rules);
            let ids = || w.buildings.keys();
            (ids().filter(|i| f.style(*i) != book.style(*i)).count(), ids().filter(|i| f.coat(*i) != book.coat(*i)).count())
        };
        let kept = count(&loaded);
        loaded.paintwork.retain(|_| false);
        let anew = count(&loaded);
        println!("{path}: {} buildings; after a load {} in another style, {} in another coat; without what is kept {} and {}; line {line} of {} bytes", w.buildings.len(), kept.0, kept.1, anew.0, anew.1, text.len());
    }
}
