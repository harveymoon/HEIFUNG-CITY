//! [r32-edit] (refactor Step 6.3) An implement redoes only what its works
//! touched (`RoadDiff`): after a long run of edits of every kind on the
//! demo district (streets, dead ends, roundabouts, roads bulldozed,
//! junctions moved, tunnels, bridges, zoning), each city is the one made
//! with the shortcuts off (`roads::set_full_rebuild`, `FULL_REROUTE`).
//!
//! What that compares, and what it does not: with them off the ground is
//! graded whole, every walker is judged, and the lanes and the junctions'
//! mends are worked out in their turn from the city, not ahead of it
//! ([r38-edit]). The lanes, the walk graph, the kerbs and the bus stops are
//! laid whole either way; for them `World::incremental_vs_full` says that
//! laying them once more from the city as it stands changes nothing. The
//! parcels near the works are recut either way (a whole recut of the map
//! is another cut, not the same one).

use super::*;
use crate::roads::RoadKind;
use crate::world::closed_ways::FULL_REROUTE;

fn street(points: Vec<Vec2>, lanes: u8) -> Gesture {
    Gesture::Road { points, lanes_fwd: lanes, lanes_bwd: lanes, curved: false, kind: RoadKind::Street, elevation: Vec::new(), car_only: None }
}

/// What a full rebuild and an incremental one must agree on, as text.
fn derived(w: &World) -> Vec<String> {
    let lanes: Vec<String> = w.traffic.net.lanes.iter().map(|l| format!("{:?} {:?}", l.points, l.next)).collect();
    let nodes: Vec<String> = w.walk.nodes.iter().map(|n| format!("{:?} {} {} {}", n.pos, n.level, n.deck, n.lifted)).collect();
    let edges: Vec<String> = w.walk.adj.iter().map(|a| format!("{:?}", a.iter().map(|e| (e.to, e.len, e.interior, e.park, e.cross, e.raised, e.gate)).collect::<Vec<_>>())).collect();
    let crossings: Vec<String> = w.walk.crossings.iter().map(|c| format!("{} {} {:?} {:?} {:?} {}", c.a, c.b, c.segment, c.kind, c.mid, c.closed)).collect();
    // (The ground is compared within `GROUND_TOLERANCE`: `ground_samples`.)
    let ground: Vec<String> = w.road_z.iter().map(|z| z.to_string()).collect();
    vec![lanes.join("\n"), nodes.join("\n"), edges.join("\n"), crossings.join("\n"), ground.join(" ")]
}

/// [r33-edit] The ground's height on a grid of points over the district.
fn ground_samples(w: &World) -> Vec<f32> {
    let mut out = Vec::new();
    for i in -40..=40 {
        for j in -40..=40 {
            out.push(w.ground_height(Vec2::new(i as f32 * 13.7, j as f32 * 13.7)));
        }
    }
    out
}

#[test]
fn an_implement_redoes_only_what_it_touched_and_makes_the_full_rebuild() {
    let mut w = World::new(WorldConfig::default());
    w.drain_events();
    crate::scenarios::demo_district(&mut w);
    // [r38-edit] A bus line, its stops on streets the edits change.
    let line = w.add_bus_route();
    let kerbs: Vec<Vec2> = w.roads.alive_segments().filter(|(_, s)| s.stop_allowed()).map(|(id, _)| w.roads.segment_points(id)).filter(|(a, b)| a.distance(*b) > 50.0).map(|(a, b)| a.lerp(b, 0.4)).step_by(4).take(8).collect();
    let stops = kerbs.into_iter().filter(|p| w.add_bus_stop(line, *p).is_ok()).count();
    assert!(stops >= 4, "a line with {stops} stops");
    // People out walking and riding, cars on the road.
    crate::world::test_util::run(&mut w, 400);
    let mut seed = 5u32;
    let mut rnd = |n: usize| {
        seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        (seed >> 8) as usize % n.max(1)
    };
    let mut kinds_done = 0;
    let mut moved = 0;
    let mut sunk_or_raised = 0;
    let mut refused: Vec<String> = Vec::new();
    for k in 0..24 {
        let streets: Vec<(Vec2, Vec2)> = w
            .roads
            .alive_segments()
            .filter(|(_, s)| s.kind == RoadKind::Street && !s.is_motorway() && s.lanes_fwd + s.lanes_bwd >= 2)
            .map(|(sid, _)| w.roads.segment_points(sid))
            .filter(|(a, b)| a.distance(*b) > 50.0)
            .collect();
        let (a, b) = streets[rnd(streets.len())];
        let mid = a.lerp(b, 0.5);
        let dir = (b - a).normalize_or_zero();
        let side = Vec2::new(-dir.y, dir.x);
        match k % 8 {
            // A new street off a built one.
            0 => {
                w.add_gesture(street(vec![mid, mid + side * 90.0], 1));
            }
            // A dead end.
            1 => {
                w.add_gesture(street(vec![mid, mid - side * 35.0], 1));
            }
            // A roundabout on a street.
            2 => {
                let _ = w.add_roundabout(mid, 18.0, 1);
            }
            // Bulldoze a road.
            3 => {
                let roads: Vec<GestureId> = w.master.gestures.iter().filter(|(_, g)| matches!(g, Gesture::Road { kind: RoadKind::Street, .. })).map(|(id, _)| *id).collect();
                let id = roads[rnd(roads.len())];
                w.remove_gesture(id);
            }
            // [r33-edit] A junction moved: the end of a street dragged 6 m.
            5 => {
                let roads: Vec<GestureId> = w.master.gestures.iter().filter(|(_, g)| matches!(g, Gesture::Road { kind: RoadKind::Street, points, .. } if points.len() >= 2)).map(|(id, _)| *id).collect();
                let id = roads[rnd(roads.len())];
                let mut g = w.master.gestures[&id].clone();
                let n = g.points().len();
                let at = g.points()[n - 1] + Vec2::new(6.0, 0.0);
                g.move_point(n - 1, at);
                w.set_gesture(id, g, true);
                moved += 1;
            }
            // [r38-edit] A tunnel under the streets beside, and a bridge over
            // them, from street to street.
            6 | 7 => {
                let z = if k % 8 == 6 { crate::roads::TUNNEL_DEPTH } else { 6.0 };
                let pts = vec![mid, mid + side * 80.0, mid + side * 180.0, mid + side * 260.0];
                w.add_gesture(Gesture::Road { points: pts, lanes_fwd: 1, lanes_bwd: 1, curved: false, kind: RoadKind::Street, elevation: vec![0.0, z, z, 0.0], car_only: None });
            }
            // Zoning alone.
            _ => {
                let c = mid + side * 30.0;
                w.add_gesture(Gesture::Zone { polygon: vec![c, c + Vec2::new(40.0, 0.0), c + Vec2::new(40.0, 40.0), c + Vec2::new(0.0, 40.0)], land_use: LandUse::Commercial });
            }
        }
        let mut full = w.exact_copy();
        FULL_REROUTE.with(|f| f.set(true));
        let was = crate::roads::set_full_rebuild(true);
        let full_ok = full.try_implement();
        crate::roads::set_full_rebuild(was);
        FULL_REROUTE.with(|f| f.set(false));
        let ok = w.try_implement();
        assert_eq!(ok.is_ok(), full_ok.is_ok(), "edit {k}");
        if ok.is_ok() {
            kinds_done += 1;
            sunk_or_raised += usize::from(k % 8 >= 6);
        }
        let (dw, df) = (derived(&w), derived(&full));
        for (i, what) in ["lanes", "walk nodes", "walk edges", "crossings", "road heights"].iter().enumerate() {
            assert!(dw[i] == df[i], "edit {k}: {what} differ");
        }
        let gap = ground_samples(&w).iter().zip(ground_samples(&full)).map(|(a, b)| (a - b).abs()).fold(0.0f32, f32::max);
        assert!(gap <= crate::world::rebuild_check::GROUND_TOLERANCE, "edit {k}: the ground differs by {gap} m");
        // (A refused edit laid nothing; what the hour's building changed
        // since the last laying is not this comparison's.)
        if ok.is_ok() {
            let gaps = w.incremental_vs_full();
            assert!(gaps.is_empty(), "edit {k}: rebuilt whole, {gaps:?}");
        }
        if w.fingerprint().expect("fingerprint") != full.fingerprint().expect("fingerprint") {
            // The first lines of the saves that differ, to say where.
            let (a, b) = (w.to_ron().expect("ron"), full.to_ron().expect("ron"));
            let (la, lb): (Vec<&str>, Vec<&str>) = (a.lines().collect(), b.lines().collect());
            let first = la.iter().zip(&lb).position(|(x, y)| x != y).unwrap_or(la.len().min(lb.len()));
            let from = first.saturating_sub(12);
            panic!("edit {k}: the city differs from line {first}:\n{}\n--- whole:\n{}", la[from..(first + 4).min(la.len())].join("\n"), lb[from..(first + 4).min(lb.len())].join("\n"));
        }
        // A refused plan is dropped: kept, it has every edit after it
        // refused too.
        if let Err(why) = ok {
            refused.push(format!("{k}: {why}"));
            w.discard_project();
        }
        crate::world::test_util::run(&mut w, 60);
    }
    assert!(kinds_done >= 16, "edits implemented: {kinds_done}, refused: {refused:#?}");
    assert!(sunk_or_raised >= 2, "tunnels and bridges built: {sunk_or_raised}");
    assert!(moved >= 2, "junctions moved: {moved}");
}
