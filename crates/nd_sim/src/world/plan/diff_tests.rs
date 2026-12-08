//! [r32-edit] (refactor Step 6.3) An implement redoes only what its works
//! touched (`RoadDiff`, the walkers' reroute by the walk graph's changed
//! area, the lanes' carry): after a series of edits of every kind on the
//! demo district, the city is the one a full rebuild makes (lanes, walk
//! graph nodes and edges, crossings, ground heights, and the whole saved
//! state: everyone's way on, every car's route).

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
    let mut ground: Vec<String> = Vec::new();
    for i in -40..=40 {
        for j in -40..=40 {
            let p = Vec2::new(i as f32 * 13.7, j as f32 * 13.7);
            ground.push(format!("{}", w.ground_height(p)));
        }
    }
    ground.extend(w.road_z.iter().map(|z| z.to_string()));
    vec![lanes.join("\n"), nodes.join("\n"), edges.join("\n"), crossings.join("\n"), ground.join(" ")]
}

#[test]
fn an_implement_redoes_only_what_it_touched_and_makes_the_full_rebuild() {
    let mut w = World::new(WorldConfig::default());
    w.drain_events();
    crate::scenarios::demo_district(&mut w);
    // People out walking and riding, cars on the road.
    crate::world::test_util::run(&mut w, 400);
    let mut seed = 5u32;
    let mut rnd = |n: usize| {
        seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        (seed >> 8) as usize % n.max(1)
    };
    let mut kinds_done = 0;
    for k in 0..7 {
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
        match k % 5 {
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
            // Zoning alone.
            _ => {
                let c = mid + side * 30.0;
                w.add_gesture(Gesture::Zone { polygon: vec![c, c + Vec2::new(40.0, 0.0), c + Vec2::new(40.0, 40.0), c + Vec2::new(0.0, 40.0)], land_use: LandUse::Commercial });
            }
        }
        let mut full = w.exact_copy();
        FULL_REROUTE.with(|f| f.set(true));
        let full_ok = full.try_implement();
        FULL_REROUTE.with(|f| f.set(false));
        let ok = w.try_implement();
        assert_eq!(ok.is_ok(), full_ok.is_ok(), "edit {k}");
        if ok.is_ok() {
            kinds_done += 1;
        }
        let (dw, df) = (derived(&w), derived(&full));
        for (i, what) in ["lanes", "walk nodes", "walk edges", "crossings", "ground"].iter().enumerate() {
            assert!(dw[i] == df[i], "edit {k}: {what} differ");
        }
        assert_eq!(w.fingerprint().expect("fingerprint"), full.fingerprint().expect("fingerprint"), "edit {k}: the city differs");
        crate::world::test_util::run(&mut w, 60);
    }
    assert!(kinds_done >= 4, "edits implemented: {kinds_done}");
}
