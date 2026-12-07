//! [sc-street] Scale pass probe for streets and civil works: builds the
//! street furniture and a few generated cities and prints the sizes the
//! game makes (bounding boxes and key heights, metres), for
//! `docs/scale/street.md`.
//!
//! cargo run --profile fast -p nd_procgen --example scale_street_probe

use glam::{Vec2, Vec3};
use nd_procgen::buildings::parts::{bench_world, bin_world, bollard_world, lamp_post_world, railway_track};
use nd_procgen::citygen::{self, CityPreset};
use nd_procgen::palette::Palette;
use nd_procgen::surface::Geometry;
use nd_sim::roads::{RoadKind, WaySpec, LANE_WIDTH, SHOULDER};

fn bbox(g: &Geometry) -> (Vec3, Vec3) {
    let (mut lo, mut hi) = (Vec3::splat(f32::MAX), Vec3::splat(f32::MIN));
    let mut eat = |m: &nd_procgen::mesh::MeshData| {
        for p in &m.positions {
            let v = Vec3::from(*p);
            lo = lo.min(v);
            hi = hi.max(v);
        }
    };
    for m in &g.parts {
        eat(m);
    }
    for layer in &g.detail {
        for m in layer {
            eat(m);
        }
    }
    (lo, hi)
}

fn show(name: &str, g: &Geometry) {
    let (lo, hi) = bbox(g);
    let s = hi - lo;
    println!("{name:<34} h {:>6.2}  x {:>6.2}  z {:>6.2}  (y {:.2}..{:.2})", s.y, s.x, s.z, lo.y, hi.y);
}

fn main() {
    let pal = Palette::default();
    println!("== props (one each, at the origin) ==");
    for h in [7.0f32, 9.0] {
        let mut g = Geometry::default();
        lamp_post_world(&mut g, Vec2::ZERO, h, pal.street_lamp);
        show(&format!("lamp post h={h}"), &g);
        println!("    lamp light at y {:.2}", g.lamps[0].y);
    }
    let mut g = Geometry::default();
    bench_world(&mut g, Vec2::ZERO, 0.0, pal.wood, [0.1; 3]);
    show("bench", &g);
    let mut g = Geometry::default();
    bin_world(&mut g, Vec2::ZERO, [0.3; 3]);
    show("litter bin", &g);
    let mut g = Geometry::default();
    bollard_world(&mut g, Vec2::ZERO, [0.3; 3]);
    show("bollard", &g);
    let g = nd_procgen::buildings::transit::bus_stops(&[(Vec2::ZERO, Vec2::X, Vec2::Y)], &pal);
    show("bus stop (pole+shelter)", &g);
    let mut g = Geometry::default();
    railway_track(&mut g, &pal, &[Vec2::ZERO, Vec2::new(20.0, 0.0)], 4.8);
    show("railway track 20 m", &g);
    let rails: Vec<f32> = g.parts[nd_procgen::surface::Surface::Metal.index()].positions.iter().map(|p| p[2]).collect();
    let (rlo, rhi) = rails.iter().fold((f32::MAX, f32::MIN), |(a, b), &z| (a.min(z), b.max(z)));
    println!("    rail outer faces z {rlo:.3}..{rhi:.3}");

    println!("\n== road cross-sections (sim) ==");
    println!("lane width {LANE_WIDTH}  shoulder {SHOULDER}  pavement {}  path half {}  rail half {}", nd_sim::zoning::SIDEWALK, nd_sim::roads::PATH_HALF_WIDTH, nd_sim::roads::RAIL_HALF_WIDTH);
    for (f, b, what) in [(1u8, 1u8, "street 1+1"), (2, 2, "avenue 2+2"), (1, 0, "ramp / one-way 1"), (3, 0, "highway carriageway 3"), (4, 4, "avenue 4+4")] {
        let hw = WaySpec::new(RoadKind::Street, f, b, None).widths().carriageway;
        println!("{what:<24} kerb to kerb {:>5.1} m, outer lane edge to kerb {:.2} m", hw * 2.0, SHOULDER);
    }
    println!("grade separation {}  underpass clearance {}  footbridge level {}  bridge deck over water {}", nd_sim::roads::GRADE_SEPARATION, nd_sim::landscape::UNDERPASS_CLEARANCE, nd_sim::junctions::FOOTBRIDGE_LEVEL, nd_sim::landscape::BRIDGE_CLEARANCE);

    println!("\n== cities: headroom under decks, signals, platforms ==");
    let saves: Vec<String> = std::env::args().skip(1).collect();
    if saves.is_empty() {
        for (preset, seed) in [(CityPreset::OldTown, 3u64), (CityPreset::GridPlaza, 5), (CityPreset::CoastalRiver, 7), (CityPreset::PerfectCity, 11)] {
            let (w, _, _) = citygen::generate_world(preset, seed);
            measure(&format!("{preset:?} seed {seed}"), &w);
        }
    }
    for path in saves {
        let w = nd_sim::World::read_save(&path).expect("load");
        measure(&path, &w);
    }
}

/// Headroom under every grade crossing (level difference less the deck
/// drawn under the upper way, `terrain::works`), the signal lamp heights and
/// the platform lengths of a city.
fn measure(name: &str, w: &nd_sim::World) {
    let mut heads: Vec<(f32, String)> = Vec::new();
    for c in w.roads.grade_crossings() {
        let (zu, zl) = (w.road_height(c.upper.0, c.upper.1), w.road_height(c.lower.0, c.lower.1));
        let (over, under) = if zu >= zl { (c.upper.0, c.lower.0) } else { (c.lower.0, c.upper.0) };
        let (o, u) = (w.roads.segment(over), w.roads.segment(under));
        if u.tunnel || o.tunnel {
            continue;
        }
        let deck = if o.viaduct { 1.2 } else if o.kind == RoadKind::Path { 0.45 } else { 1.4 };
        let kind = |s: &nd_sim::Segment| if s.is_highway() { "hwy" } else if s.ramp { "ramp" } else if s.is_rail() { "rail" } else if s.kind == RoadKind::Path { "path" } else { "street" };
        heads.push(((zu - zl).abs() - deck - 0.05, format!("{} over {} at ({:.0},{:.0})", kind(o), kind(u), c.at.x, c.at.y)));
    }
    heads.sort_by(|a, b| a.0.total_cmp(&b.0));
    let sig = nd_procgen::street::signal_posts(&w.roads, &w.traffic.net);
    let peds = nd_procgen::street::ped_signal_posts(&w.roads, &w.traffic.net);
    let plats: Vec<f32> = w.buildings.values().filter_map(|b| b.rail.as_ref()).map(|l| l.platform[0].distance(l.platform[1])).collect();
    let under_45 = heads.iter().filter(|h| h.0 < 4.5).count();
    println!(
        "{name}: {} grade crossings ({under_45} under 4.5 m headroom), headroom min {:.2} median {:.2} max {:.2}; {} signal lamps (y {:.2}), {} walk lamps (y {:.2}); platforms {:?}",
        heads.len(),
        heads.first().map_or(0.0, |h| h.0),
        heads.get(heads.len() / 2).map_or(0.0, |h| h.0),
        heads.last().map_or(0.0, |h| h.0),
        sig.len(),
        sig.first().map_or(0.0, |s| s.lamp.y),
        peds.len(),
        peds.first().map_or(0.0, |s| s.lamp.y),
        plats.iter().map(|p| p.round()).collect::<Vec<_>>()
    );
    for h in heads.iter().take(6) {
        println!("    lowest: {:.2} m  {}", h.0, h.1);
    }
}
