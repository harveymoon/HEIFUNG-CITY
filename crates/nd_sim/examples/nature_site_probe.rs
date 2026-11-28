//! [r19-nature] Unzoned parcels on a street up a hillside on a save: where a
//! nature park could go (relief across the parcel, its centre). Not part of
//! the game.
//!
//! cargo run --profile fast -p nd_sim --example nature_site_probe -- <save.ron>
use nd_sim::World;

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let w = World::read_save(&args[1]).expect("load");
    let mut rows: Vec<(f32, String)> = Vec::new();
    for (i, p) in w.parcels.parcels.iter().enumerate() {
        if p.lot.is_some() || p.land_use.is_some() || !p.street_frontage {
            continue;
        }
        let n = p.polygon.len();
        let pts: Vec<_> = (0..n).map(|k| p.polygon[k]).chain(std::iter::once(p.center)).collect();
        let (lo, hi) = pts.iter().map(|q| w.landscape.height(*q)).fold((f32::MAX, f32::MIN), |(a, b), h| (a.min(h), b.max(h)));
        if w.landscape.is_water(p.center) {
            continue;
        }
        rows.push((hi - lo, format!("parcel {i} at ({:.1},{:.1}) area {:.0} relief {:.1} rough {} hillside {}", p.center.x, p.center.y, p.area, hi - lo, p.rough, p.hillside)));
    }
    rows.sort_by(|a, b| b.0.total_cmp(&a.0));
    for (_, r) in rows.iter().take(40) {
        println!("{r}");
    }
    println!("pads/nature: {} nature lots", w.lots.values().filter(|l| l.shore.nature).count());
}
