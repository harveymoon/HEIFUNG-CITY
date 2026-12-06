//! [r30-ringlots] (PT31-30) Parcels round ring roads in a saved city,
//! before the load's gap repair (the `ND_NO_GAP_REPAIR`) and
//! after it: parcels and usable (home-zonable) area within each group of
//! rings and over the whole map, and the land within reach of a road that
//! no parcel covers.
//! `cargo run --profile fast -p nd_sim --features probes --example r30_ringlots_probe -- <save.ron>...`
use glam::Vec2;
use nd_sim::World;

fn load(path: &str, skip_repair: bool) -> World {
    let mut text = String::new();
    let bytes = std::fs::read(path).expect("read");
    if bytes.starts_with(&[0x1f, 0x8b]) {
        use std::io::Read;
        flate2::read::GzDecoder::new(&bytes[..]).read_to_string(&mut text).expect("gunzip");
    } else {
        text = String::from_utf8(bytes).expect("utf8");
    }
    if skip_repair {
        std::env::set_var("ND_NO_GAP_REPAIR", "1");
    } else {
        std::env::remove_var("ND_NO_GAP_REPAIR");
    }
    World::from_ron(&text).expect("load")
}

fn stats(w: &World, within: impl Fn(Vec2) -> bool) -> (usize, f32, usize, f32) {
    let ps: Vec<_> = w.parcels.parcels.iter().filter(|p| within(p.center)).collect();
    let usable: Vec<_> = ps.iter().filter(|p| p.path_frontage && !p.rough && !p.under_deck).collect();
    (ps.len(), ps.iter().map(|p| p.area).sum(), usable.len(), usable.iter().map(|p| p.area).sum())
}

fn main() {
    for path in std::env::args().skip(1) {
        println!("== {path}");
        let before = load(&path, true);
        let t = std::time::Instant::now();
        let after = load(&path, false);
        println!("load with repair {:.1} s; migrations {:?}", t.elapsed().as_secs_f64(), after.load_report.as_ref().map(|r| r.migrations.clone()));
        // Groups of rings sharing a centre (nested), each with its outer reach.
        let mut groups: Vec<(Vec2, f32, usize)> = Vec::new();
        for r in &before.roads.rings {
            match groups.iter_mut().find(|g| g.0.distance(r.center) < 10.0) {
                Some(g) => {
                    g.1 = g.1.max(r.radius);
                    g.2 += 1;
                }
                None => groups.push((r.center, r.radius, 1)),
            }
        }
        groups.sort_by(|a, b| b.2.cmp(&a.2).then(b.1.total_cmp(&a.1)));
        let mut tot = [(0usize, 0f32, 0usize, 0f32); 2];
        for (c, r, n) in &groups {
            let reach = r + 70.0;
            let within = |p: Vec2| p.distance(*c) < reach;
            let b = stats(&before, within);
            let a = stats(&after, within);
            for (t, s) in tot.iter_mut().zip([b, a]) {
                t.0 += s.0;
                t.1 += s.1;
                t.2 += s.2;
                t.3 += s.3;
            }
            if *n >= 2 || a.0 != b.0 {
                println!("  rings x{n} at ({:.0},{:.0}) r {:.0}: parcels {} -> {}, usable {} -> {} ({:.0} -> {:.0} m2)", c.x, c.y, r, b.0, a.0, b.2, a.2, b.3, a.3);
            }
        }
        println!("  round all {} ring groups: parcels {} -> {}, usable {} -> {} ({:.0} -> {:.0} m2)", groups.len(), tot[0].0, tot[1].0, tot[0].2, tot[1].2, tot[0].3, tot[1].3);
        let b = stats(&before, |_| true);
        let a = stats(&after, |_| true);
        println!("  whole map: parcels {} -> {}, usable {} -> {} ({:.0} -> {:.0} m2), all parcel area {:.0} -> {:.0} m2", b.0, a.0, b.2, a.2, b.3, a.3, b.1, a.1);
        println!("  lots {} -> {}, buildings {} -> {}", before.lots.len(), after.lots.len(), before.buildings.len(), after.buildings.len());
        // Where the pointer of PT31-30 was asked about: (-733,-1360) on DC2.
        for q in [Vec2::new(-733.0, -1360.0), Vec2::new(-700.0, -1300.0)] {
            println!("  at ({:.0},{:.0}): before parcel {:?} why {:?}; after parcel {:?} why {:?}", q.x, q.y, before.parcels.at(q).is_some(), before.no_parcel_why(q), after.parcels.at(q).is_some(), after.no_parcel_why(q));
        }
    }
}
