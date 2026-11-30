//! [r23-views] Where the things to look at are in a save: land owned, the
//! view extent, the sea's islands and the ferry islands. Not part of the game.
//! `cargo run --example view_extent_probe -- <save.ron>`
use nd_sim::World;

fn main() {
    let path = std::env::args().nth(1).expect("save path");
    let w = World::read_save(&path).expect("load");
    println!("flat {} grown {} tiles {:?}", w.landscape.is_flat(), w.landscape.is_grown(), w.landscape.tiles);
    println!("owned {:?}", w.landscape.owned_bounds());
    let t = std::time::Instant::now();
    let e = w.view_extent();
    println!("view_extent {:?} in {:.3} ms", e, t.elapsed().as_secs_f64() * 1000.0);
    if let Some(sea) = w.landscape.sea_now() {
        for (k, i) in sea.islands.iter().enumerate() {
            let lo = i.iter().fold(glam::Vec2::splat(f32::MAX), |a, p| a.min(*p));
            let hi = i.iter().fold(glam::Vec2::splat(f32::MIN), |a, p| a.max(*p));
            println!("sea island {k}: {lo:.0} .. {hi:.0}");
        }
    }
    for (k, i) in w.connectivity.islands.iter().enumerate() {
        println!("ferry island {k}: centre {:.0} box {:.0} .. {:.0} lots {}", i.center, i.lo, i.hi, i.lots.len());
    }
    let far = w.lots.iter().map(|(_, l)| l.center).max_by(|a, b| a.x.abs().max(a.y.abs()).total_cmp(&b.x.abs().max(b.y.abs())));
    println!("farthest lot {far:?}");
}

