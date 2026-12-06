//! [r30-roads] What the one road profile changed on a city: pieces whose
//! class (highway or not), deck width or earthwork rule differs between the
//! old lanes-only guess and the profile (`Segment::profile`).
//!
//! `cargo run --profile fast -p nd_sim --features probes --example r30_profile_probe -- <save.ron>...`

use nd_sim::roads::{RoadKind, WaySpec, LANE_WIDTH, SHOULDER};
use nd_sim::World;

/// The deck half width as the sim had it: from the lanes alone.
fn old_deck(kind: RoadKind, fwd: u8, bwd: u8) -> f32 {
    match kind {
        RoadKind::Street => {
            let (f, b) = if fwd == 0 && bwd == 0 { (1, 1) } else { (fwd, bwd) };
            let motorway = (f == 0) != (b == 0);
            (f + b) as f32 * LANE_WIDTH * 0.5 + SHOULDER + if motorway { 0.6 } else { nd_sim::zoning::SIDEWALK }
        }
        RoadKind::Path => nd_sim::roads::PATH_HALF_WIDTH + 0.6,
        RoadKind::Rail => nd_sim::roads::RAIL_HALF_WIDTH + 0.6,
    }
}

fn main() {
    for city in std::env::args().skip(1) {
        let w = World::read_save(&city).unwrap_or_else(|e| panic!("{city}: {e}"));
        let (mut pieces, mut lanes_highway, mut deck_changed, mut viaduct_deck, mut band) = (0, 0, 0, 0, 0);
        let mut shown = 0;
        for (sid, s) in w.roads.alive_segments() {
            pieces += 1;
            let blind = WaySpec { car_only: None, ..s.spec() }.laying().highway;
            if blind != s.is_highway() {
                lanes_highway += 1;
                if shown < 6 {
                    let (a, b) = w.roads.segment_points(sid);
                    println!("  {} {}+{} use {:?}: lanes say highway, set {:?} at ({:.0},{:.0})-({:.0},{:.0})", sid.0, s.lanes_fwd, s.lanes_bwd, s.road_use(), s.car_only, a.x, a.y, b.x, b.y);
                    shown += 1;
                }
                if !s.bridge && !s.viaduct && !s.tunnel && !s.ramp && !s.is_motorway() {
                    band += 1;
                }
            }
            let (old, new) = (old_deck(s.kind, s.lanes_fwd, s.lanes_bwd), s.widths().deck);
            if (old - new).abs() > 0.01 {
                deck_changed += 1;
                if s.viaduct {
                    viaduct_deck += 1;
                    if viaduct_deck <= 4 {
                        let (a, b) = w.roads.segment_points(sid);
                        println!("  viaduct {} {}+{} {:?}: deck {:.2} -> {:.2} m at ({:.0},{:.0})-({:.0},{:.0})", sid.0, s.lanes_fwd, s.lanes_bwd, s.road_use(), old, new, a.x, a.y, b.x, b.y);
                    }
                }
            }
        }
        println!("{city}: pieces {pieces}; highway by lanes but not by use {lanes_highway} (on the land, earthwork band now held: {band}); deck width changed {deck_changed} (viaducts {viaduct_deck}); columns {}", w.pillars.len());
    }
}
