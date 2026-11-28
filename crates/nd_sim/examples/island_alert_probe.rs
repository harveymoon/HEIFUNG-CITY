//! [r19-island] Headless count of the walk-network Stranded alerts in a
//! city: each stranded walk area with its people, whether the straight line
//! to the main network crosses water, and whether it is quiet now
//! (`across_water`: straight line over water and no dry land joining it).
//!
//! `island_alert_probe <save.ron>`. Not part of the game.
use nd_sim::world::connectivity::{AlertKind, Net};
use nd_sim::World;

fn main() {
    let path = std::env::args().nth(1).expect("save path");
    let mut w = World::read_save(&path).expect("load");
    w.connectivity.alerts.clear();
    w.connectivity.alerted.clear();
    w.refresh_connectivity();
    let t = std::time::Instant::now();
    w.refresh_connectivity();
    let ms = t.elapsed().as_secs_f64() * 1000.0;
    // Re-arm (the second refresh saw them alerted) and count once more.
    w.connectivity.alerts.clear();
    w.connectivity.alerted.clear();
    w.refresh_connectivity();
    let main_pts: Vec<nd_sim::Vec2> = w.lots.iter().filter(|(l, x)| x.building.is_some() && !x.shore.beach && !w.lot_cut_off(*l, Net::Walk)).map(|(_, x)| x.center).collect();
    let (mut old, mut straight, mut now) = (0, 0, 0);
    println!("day {} pop {} landscape {:?}; refresh {:.1} ms", w.clock.day(), w.citizens.len(), w.landscape, ms);
    for a in w.stranded_areas().iter().filter(|a| a.net == Net::Walk) {
        let people = a.residents + a.workers + a.here_now;
        let line = w.lots_across_water(&a.lots, &main_pts);
        if people > 0 {
            old += 1;
            straight += (!line) as u32;
            now += (!a.across_water) as u32;
        }
        println!("  walk area comp {} at ({:.0},{:.0}) lots {} people {} (live {} work {} here {}): straight line over water {}, across_water {} -> {}", a.comp, a.center.x, a.center.y, a.lots.len(), people, a.residents, a.workers, a.here_now, line, a.across_water, if people == 0 { "no alert (empty)" } else if a.across_water { "quiet" } else { "ALERT" });
    }
    // A mainland pocket still alerts: every main-network lot, taken as if
    // it were a pocket, must stand on the land the main network floods to
    // (so `across_water` would be false for it whatever the straight line).
    if let Some(reach) = w.landscape.land_reach(&main_pts) {
        let t = std::time::Instant::now();
        let _ = w.landscape.land_reach(&main_pts);
        let flood_ms = t.elapsed().as_secs_f64() * 1000.0;
        let v: Vec<Option<bool>> = main_pts.iter().map(|p| reach.reaches(&w.landscape, *p)).collect();
        let (yes, no, off) = (v.iter().filter(|x| **x == Some(true)).count(), v.iter().filter(|x| **x == Some(false)).count(), v.iter().filter(|x| x.is_none()).count());
        println!("main-network lots on the main land: {yes} joined, {no} not, {off} no dry cell/off raster (flood {flood_ms:.1} ms)");
        for a in w.stranded_areas().iter().filter(|a| a.net == Net::Walk) {
            let r: Vec<Option<bool>> = a.lots.iter().map(|l| reach.reaches(&w.landscape, w.lots[*l].center)).collect();
            println!("  area comp {}: lots joined by land to the main network {} of {}", a.comp, r.iter().filter(|x| **x == Some(true)).count(), r.len());
        }
        // The same lots seen from across the water: a main-network lot whose
        // straight line to another main lot crosses water (a bay) would have
        // gone quiet under the straight-line test alone.
        let bay = main_pts.iter().enumerate().step_by((main_pts.len() / 400).max(1)).filter(|(i, p)| {
            let others: Vec<nd_sim::Vec2> = main_pts.iter().enumerate().filter(|(j, q)| j != i && q.distance(**p) > 60.0).map(|(_, q)| *q).collect();
            others.iter().copied().min_by(|a, b| a.distance_squared(**p).total_cmp(&b.distance_squared(**p))).is_some_and(|q| { let n = (p.distance(q) / 4.0).ceil().max(1.0) as u32; (1..n).any(|k| w.landscape.is_water(p.lerp(q, k as f32 / n as f32))) })
        }).count();
        println!("  sampled main lots whose nearest other main lot (>60 m) lies across water: {bay}");
    }
    let alerts = w.connectivity.alerts.iter().filter(|a| a.kind == AlertKind::Stranded(Net::Walk)).count();
    println!("walk Stranded alerts: before r19-island {old}, straight-line only {straight}, now {now} (alert list after refresh: {alerts}); ferry islands {}", w.connectivity.islands.len());
}
