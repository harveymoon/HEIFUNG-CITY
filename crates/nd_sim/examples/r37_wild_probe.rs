//! [r37-wild] The wild-land counts for one game day per city (the before
//! and after of the round's live-bug items): park dealers and litter (all
//! parks and the nature-sub-zone parks), brush fires and burnt cells, hours
//! wet (washing in) and muddy (dirt tracks), fire-ban hours.
//! `cargo run --profile fast -p nd_sim --features probes --example r37_wild_probe -- <save.ron>...`
use nd_minds::{HybridMind, MockBackend};
use nd_sim::World;

fn main() {
    for city in std::env::args().skip(1) {
        let mut w = World::read_save(&city).unwrap_or_else(|e| panic!("{city}: {e}"));
        let mut minds = HybridMind::new(Box::new(MockBackend::default()));
        let (fires0, cells0) = (w.wild.fires_total, w.wild.stats.cells_burnt_total);
        let (mut wet, mut muddy, mut ban) = (0, 0, 0);
        for k in 0..24 * 60 {
            w.tick(&mut minds);
            w.drain_events();
            if k % 60 == 30 {
                wet += nd_sim::yards::wet(&w.weather) as u32;
                muddy += w.tracks_muddy() as u32;
                ban += w.wild.ban as u32;
            }
        }
        let nature = |s: &nd_sim::parks::ParkState| s.lots.iter().any(|l| w.lots.get(*l).is_some_and(|x| x.shore.nature));
        let parks = &w.parks.parks;
        let n_nat = parks.values().filter(|s| nature(s)).count();
        let dealers: u32 = parks.values().map(|s| s.dealers as u32).sum();
        let dealers_nat: u32 = parks.values().filter(|s| nature(s)).map(|s| s.dealers as u32).sum();
        let litter = parks.values().map(|s| s.trash).sum::<f32>() / parks.len().max(1) as f32;
        let litter_nat = parks.values().filter(|s| nature(s)).map(|s| s.trash).sum::<f32>() / n_nat.max(1) as f32;
        println!(
            "{city}: parks {} (nature {n_nat}) dealers {dealers} (nature {dealers_nat}) litter mean {litter:.3} (nature {litter_nat:.3}) | fires {} cells burnt {} | hours wet {wet} muddy {muddy} ban {ban} | national parks {} campgrounds {}",
            parks.len(),
            w.wild.fires_total - fires0,
            w.wild.stats.cells_burnt_total - cells0,
            w.wild.parks.len(),
            w.wild.campgrounds.len()
        );
    }
}
