//! [r27-junctionlook] What is drawn round the complex junctions of a save
//! (grade separations, ramps, interchanges, rings), and how much of it is
//! broken. Not part of the game.
//!
//! `cargo run --profile fast -p nd_procgen --example junction_look_probe -- <save.ron> [x y radius]`
//!
//! Lists the complex junctions (clusters of nodes where a motorway, ramp or
//! ring meets another way, or ways cross at different heights), then the
//! defect counts (`nd_procgen::terrain::junction_look_defects`) over them:
//! - `terrain_over_road`: road surface samples (1 m grid over lanes and
//!   pavements) with the drawn ground (`TerrainProbe`, holes left out) more
//!   than 5 cm above the surface;
//! - `loose_wall_pieces`: earthwork wall runs under 8 m long (a block
//!   standing alone);
//! - `wall_steps`: places where a wall's top jumps more than 0.5 m from one
//!   piece to the next;
//! - `floating_wall_m` / `buried_wall_m`: wall whose coping's back edge
//!   floats over the drawn ground with nothing under it, or lies under it;
//! - `apron_m2`: flat concrete drawn over the ground at an underpass
//!   (the apron under a bridge).
//!
//! With `ND_PROBE_OVER=1` the ways with ground over them, worst first.
//!   With `ND_PROBE_SOURCES=1` the triangle count of each works source in
//!   the area.
use glam::Vec2;
use nd_procgen::surface::Geometry;
use nd_sim::World;

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let w = World::read_save(&args[1]).expect("load");
    let area: Option<(Vec2, f32)> = (args.len() >= 5).then(|| {
        let f: Vec<f32> = args[2..5].iter().map(|s| s.parse().unwrap()).collect();
        (Vec2::new(f[0], f[1]), f[2])
    });
    println!("flat {} relief {} segments {}", w.landscape.is_flat(), w.relief, w.roads.alive_segments().count());
    let spots = nd_procgen::terrain::complex_junctions(&w);
    println!("complex junctions: {}", spots.len());
    for s in &spots {
        println!("  ({:.0}, {:.0}) r {:.0}: {}", s.at.x, s.at.y, s.radius, s.why);
    }
    let areas: Vec<(Vec2, f32)> = match area {
        Some(a) => vec![a],
        None => spots.iter().map(|s| (s.at, s.radius)).collect(),
    };
    let d = nd_procgen::terrain::junction_look_defects(&w, &areas);
    println!("defects: {d:?}");
    if std::env::var_os("ND_PROBE_OVER").is_some() {
        let (_, over) = nd_procgen::terrain::terrain_over_road_samples(&w, &areas);
        let mut by: std::collections::BTreeMap<u32, (usize, f32, Vec2)> = Default::default();
        for (sid, p, e) in &over {
            let x = by.entry(sid.0).or_insert((0, 0.0, *p));
            x.0 += 1;
            if *e > x.1 {
                x.1 = *e;
                x.2 = *p;
            }
        }
        let mut v: Vec<_> = by.into_iter().collect();
        v.sort_by(|a, b| b.1 .0.cmp(&a.1 .0));
        for (sid, (n, e, p)) in v.iter().take(40) {
            let s = w.roads.segment(nd_sim::roads::SegmentId(*sid));
            let hold = nd_sim::landscape::earthwork_hold(&w.landscape, &w.roads, &w.road_z, &w.road_inner, nd_sim::roads::SegmentId(*sid));
            println!("  seg {sid} ramp {} motorway {} ring {} bridge {} viaduct {} hold {hold:?}: {n} over, worst {e:.2} m at ({:.0}, {:.0})", s.ramp, s.is_motorway(), s.ring, s.bridge, s.viaduct, p.x, p.y);
        }
    }
    if std::env::var_os("ND_PROBE_SOURCES").is_some() {
        let pal = nd_procgen::palette::Palette::default();
        let concrete = nd_procgen::color::mul(pal.concrete(0), 0.85);
        let steel = nd_procgen::color::mul(pal.steel, 0.8);
        let inside = |g: &Geometry| -> usize {
            let mut n = 0;
            for (_, m) in g.iter() {
                for t in m.indices.chunks_exact(3) {
                    let p = m.positions[t[0] as usize];
                    let q = Vec2::new(p[0], p[2]);
                    if areas.iter().any(|(c, r)| q.distance(*c) <= *r) {
                        n += 1;
                    }
                }
            }
            n
        };
        let mut g = Geometry::default();
        nd_procgen::terrain::tunnel_works(&w, &mut g, concrete, steel);
        println!("  tunnel_works (earthwork walls) tris {}", inside(&g));
        let mut g = Geometry::default();
        nd_procgen::terrain::bench_verges(&w, &mut g, concrete);
        println!("  bench_verges tris {}", inside(&g));
        let mut g = Geometry::default();
        nd_procgen::terrain::viaducts(&w, &mut g, concrete, steel);
        println!("  viaducts tris {}", inside(&g));
        let (walls, caps) = nd_procgen::terrain::retaining_walls(&w, &pal);
        let mut g = Geometry::default();
        g.part(nd_procgen::surface::Surface::Concrete).append(&walls);
        g.part(nd_procgen::surface::Surface::Dirt).append(&caps);
        println!("  retaining_walls tris {}", inside(&g));
        let (floors, sides) = nd_procgen::lot_ground::lot_ground(&w, &pal);
        let mut g = Geometry::default();
        g.part(nd_procgen::surface::Surface::Concrete).append(&sides);
        g.part(nd_procgen::surface::Surface::Dirt).append(&floors);
        println!("  lot_ground tris {}", inside(&g));
        let g = nd_procgen::terrain::waterworks(&w, &pal);
        println!("  waterworks total tris {}", inside(&g));
    }
}
