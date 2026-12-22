//! [r32-edit] (refactor Step 6.3) An implement redoes only what its works
//! touched (`RoadDiff`): after a long run of edits of every kind on the
//! demo district (streets, curved ones, dead ends, roundabouts, roads
//! bulldozed, junctions moved, tunnels, bridges, roads set to Cars only and
//! back, roads turned to gravel, paths joined to parks, parks gone with
//! their paths, zoning), each city is the one made with the shortcuts off
//! (`roads::set_full_rebuild`, `FULL_REROUTE`).
//!
//! What that compares, and what it does not: with them off the ground is
//! graded whole, every walker is judged, and the lanes and the junctions'
//! mends are worked out in their turn from the city, not ahead of it
//! ([r38-edit]). The lanes, the walk graph, the curbs and the bus stops are
//! laid whole either way; for them `World::incremental_vs_full` says that
//! laying them once more from the city as it stands changes nothing. The
//! parcels near the works are recut either way (a whole recut of the map
//! is another cut, not the same one), but with the shortcuts off never
//! from the recuts kept (`recut_parcels`, `recut_region`), so a kept one
//! that no longer fits shows.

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

/// Implement `w`'s project, and on a copy with the shortcuts off: the same
/// answer and the same city, or a panic saying where not.
fn implement_both_ways(w: &mut World, what: &str) -> Result<(), String> {
    let mut full = w.exact_copy();
    let walk_before = w.walk.version;
    FULL_REROUTE.with(|f| f.set(true));
    let was = crate::roads::set_full_rebuild(true);
    let full_ok = full.try_implement();
    crate::roads::set_full_rebuild(was);
    FULL_REROUTE.with(|f| f.set(false));
    let ok = w.try_implement();
    assert_eq!(ok.is_ok(), full_ok.is_ok(), "{what}");
    let (dw, df) = (derived(w), derived(&full));
    for (i, part) in ["lanes", "walk nodes", "walk edges", "crossings", "road heights"].iter().enumerate() {
        assert!(dw[i] == df[i], "{what}: {part} differ");
    }
    let gap = ground_samples(w).iter().zip(ground_samples(&full)).map(|(a, b)| (a - b).abs()).fold(0.0f32, f32::max);
    assert!(gap <= crate::world::rebuild_check::GROUND_TOLERANCE, "{what}: the ground differs by {gap} m");
    // (A refused edit, or one that changed nothing, laid nothing; what the
    // hour's building and land values changed since the last laying is not
    // this comparison's.)
    if ok.is_ok() && w.walk.version != walk_before {
        let gaps = w.incremental_vs_full();
        assert!(gaps.is_empty(), "{what}: rebuilt whole, {gaps:?}");
    }
    if w.fingerprint().expect("fingerprint") != full.fingerprint().expect("fingerprint") {
        // The first lines of the saves that differ, to say where.
        let (a, b) = (w.to_ron().expect("ron"), full.to_ron().expect("ron"));
        let (la, lb): (Vec<&str>, Vec<&str>) = (a.lines().collect(), b.lines().collect());
        let first = la.iter().zip(&lb).position(|(x, y)| x != y).unwrap_or(la.len().min(lb.len()));
        let from = first.saturating_sub(12);
        panic!("{what}: the city differs from line {first}:\n{}\n--- whole:\n{}", la[from..(first + 4).min(la.len())].join("\n"), lb[from..(first + 4).min(lb.len())].join("\n"));
    }
    ok
}

/// Kinds of edit the random-edits test goes around.
const KINDS: usize = 14;

#[test]
fn an_implement_redoes_only_what_it_touched_and_makes_the_full_rebuild() {
    let mut w = World::new(WorldConfig::default());
    w.drain_events();
    crate::scenarios::demo_district(&mut w);
    // [r42-hkbugs] Enough to buy out what the edits take.
    w.economy.treasury = 100_000_000.0;
    // [r38-edit] A bus line, its stops on streets the edits change.
    let line = w.add_bus_route();
    let curbs: Vec<Vec2> = w.roads.alive_segments().filter(|(_, s)| s.stop_allowed()).map(|(id, _)| w.roads.segment_points(id)).filter(|(a, b)| a.distance(*b) > 50.0).map(|(a, b)| a.lerp(b, 0.4)).step_by(4).take(8).collect();
    let stops = curbs.into_iter().filter(|p| w.add_bus_stop(line, *p).is_ok()).count();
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
    // The road whose use was changed, and what it was.
    let mut used: Option<(GestureId, Option<bool>)> = None;
    let (mut uses, mut joined, mut trimmed) = (0, 0, 0);
    for k in 0..3 * KINDS {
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
        match k % KINDS {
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
                let z = if k % KINDS == 6 { crate::roads::TUNNEL_DEPTH } else { 7.0 };
                let pts = vec![mid, mid + side * 80.0, mid + side * 180.0, mid + side * 260.0];
                w.add_gesture(Gesture::Road { points: pts, lanes_fwd: 1, lanes_bwd: 1, curved: false, kind: RoadKind::Street, elevation: vec![0.0, z, z, 0.0], car_only: None });
            }
            // [r38-edit] A road set to Cars only (or Mixed), and the next
            // edit sets it back: the land is the first land again.
            8 => {
                let ways: Vec<GestureId> = w.roads.alive_segments().filter(|(_, s)| s.kind == RoadKind::Street && !s.ring && s.lanes() >= 2).filter_map(|(_, s)| s.way.map(GestureId)).filter(|id| w.master.gestures.contains_key(id)).collect();
                let id = ways[rnd(ways.len())];
                let mut g = w.master.gestures[&id].clone();
                if let Gesture::Road { car_only, .. } = &mut g {
                    used = Some((id, *car_only));
                    *car_only = Some(*car_only != Some(true));
                }
                w.set_gesture(id, g, true);
            }
            9 => {
                if let Some((id, was)) = used.take() {
                    let mut g = w.master.gestures[&id].clone();
                    if let Gesture::Road { car_only, .. } = &mut g {
                        uses += usize::from(*car_only != was);
                        *car_only = was;
                    }
                    w.set_gesture(id, g, true);
                }
            }
            // [r38-edit] A street left to go back to gravel, with a new one
            // off it.
            10 => {
                if let Some(way) = w.roads.nearest_where(mid, |s| s.is_street()).and_then(|(sid, ..)| w.roads.segment(sid).way) {
                    w.set_way_surface(GestureId(way), crate::roads::WaySurface::Gravel);
                }
                w.add_gesture(street(vec![mid, mid + side * 70.0], 1));
            }
            // [r38-edit] A curved street from one to the next.
            11 => {
                let points = vec![mid, mid + side * 60.0 + dir * 20.0, mid + side * 120.0 - dir * 20.0, mid + side * 190.0];
                w.add_gesture(Gesture::Road { points, lanes_fwd: 1, lanes_bwd: 1, curved: true, kind: RoadKind::Street, elevation: Vec::new(), car_only: None });
            }
            // [r38-edit] Paths to a few of the parks' gates (not every one is
            // joined: a park's other side may be another park), and the next
            // edit drives a street along a gate: the path there is cut back.
            // (Gates with a building in the path's way are passed over: over
            // a depot or a yard the whole project would be refused.)
            12 => {
                let stub = |gate: Vec2| {
                    let park = w.lots.values().filter(|l| l.land_use == LandUse::Park).min_by(|a, b| a.center.distance(gate).total_cmp(&b.center.distance(gate))).map_or(gate, |l| l.center);
                    let out = (gate - park).normalize_or_zero();
                    vec![gate + out * 40.0, gate + out * 20.0, gate]
                };
                let clear = |points: &[Vec2]| {
                    let reach = |l: &crate::zoning::Lot| (1..=20).any(|i| crate::geom::point_in_polygon(points[2].lerp(points[0], i as f32 / 20.0), &l.polygon));
                    !w.lots.values().any(|l| l.building.is_some() && l.land_use != LandUse::Park && reach(l))
                };
                let gates: Vec<Vec<Vec2>> = w.grounds_junctions().iter().filter(|j| j.kind == crate::walk::GroundsKind::Park && !j.attached).map(|j| stub(j.pos)).filter(|p| clear(p)).collect();
                let first = rnd(gates.len());
                for points in gates.iter().cycle().skip(first).step_by(3).take(gates.len().min(6)).cloned() {
                    w.add_gesture(Gesture::Road { points, lanes_fwd: 0, lanes_bwd: 0, curved: false, kind: RoadKind::Path, elevation: Vec::new(), car_only: None });
                }
            }
            13 => {
                if let Some(link) = w.path_links.links.last().cloned() {
                    let points = w.master.gestures[&link.gesture].points().to_vec();
                    let inner = if points[0].distance(link.pos) < 0.05 { points[1] } else { points[points.len() - 2] };
                    let along = (link.pos - inner).normalize_or_zero().perp() * 45.0;
                    w.add_gesture(street(vec![link.pos - along, link.pos + along], 1));
                }
            }
            // Zoning alone: some open land made a park, and a shop's corner.
            _ => {
                let open: Vec<usize> = (0..w.parcels.parcels.len()).filter(|&i| w.parcels.parcels[i].street_frontage && w.parcels.parcels[i].lot.is_none_or(|l| w.lots.get(l).is_none_or(|l| l.building.is_none()))).collect();
                if !open.is_empty() {
                    let at = w.parcels.parcels[open[rnd(open.len())]].center;
                    let ids: Vec<usize> = open.iter().copied().filter(|&i| w.parcels.parcels[i].center.distance(at) < 45.0).collect();
                    w.paint_parcels(&ids, Some(LandUse::Park), None);
                }
                let c = mid + side * 30.0;
                w.add_gesture(Gesture::Zone { polygon: vec![c, c + Vec2::new(40.0, 0.0), c + Vec2::new(40.0, 40.0), c + Vec2::new(0.0, 40.0)], land_use: LandUse::Commercial });
            }
        }
        let ok = implement_both_ways(&mut w, &format!("edit {k}"));
        if ok.is_ok() {
            kinds_done += 1;
            sunk_or_raised += usize::from(matches!(k % KINDS, 6 | 7));
        }
        joined = joined.max(w.path_links.links.len());
        trimmed += w.drain_events().iter().filter(|e| matches!(e, crate::events::SimEvent::PathTrimmed { .. })).count();
        // A refused plan is dropped: kept, it has every edit after it
        // refused too.
        if let Err(why) = ok {
            refused.push(format!("{k}: {why}"));
            w.discard_project();
        }
        crate::world::test_util::run(&mut w, 60);
    }
    assert!(uses >= 2 && joined >= 1 && trimmed >= 2, "uses set back {uses}, paths joined {joined}, cut back {trimmed}");
    assert!(kinds_done >= 28, "edits implemented: {kinds_done}, refused: {refused:#?}");
    assert!(sunk_or_raised >= 2, "tunnels and bridges built: {sunk_or_raised}");
    assert!(moved >= 2, "junctions moved: {moved}");
}

/// [r38-edit] (Review) A street set to Cars only fronts nothing; set back to
/// Mixed it has its parcels again. The recut's kept land was told by the
/// streets' places and lanes but not their use, so the street got none.
#[test]
fn a_street_set_to_cars_only_and_back_has_its_parcels_again() {
    let mut w = World::new(WorldConfig::default());
    w.add_gesture(street(vec![Vec2::new(-300.0, 0.0), Vec2::new(300.0, 0.0)], 1));
    w.try_implement().expect("the main street");
    let side = w.add_gesture(street(vec![Vec2::ZERO, Vec2::new(0.0, 400.0)], 1));
    w.try_implement().expect("the side street");
    let along = |w: &World| w.parcels.parcels.iter().filter(|p| p.center.y > 150.0).count();
    let (all, first) = (w.parcels.parcels.len(), along(&w));
    assert!(first >= 20, "{first} parcels along the side street");
    for (k, cars) in [true, false, true, false].into_iter().enumerate() {
        let mut g = w.master.gestures[&side].clone();
        if let Gesture::Road { car_only, .. } = &mut g {
            *car_only = Some(cars);
        }
        w.set_gesture(side, g, true);
        implement_both_ways(&mut w, &format!("change {k}, cars only {cars}")).expect("the use changes");
        if cars {
            assert_eq!(along(&w), 0, "change {k}: a street for cars only fronts nothing");
        } else {
            assert_eq!((w.parcels.parcels.len(), along(&w)), (all, first), "change {k}: Mixed again");
        }
    }
}

/// [r38-edit] (Review) Zoning alone can lay the roads again: the park a path
/// is joined to goes, and the path is cut back (`settle_path_links`). The
/// junctions by it are then mended on the roads as laid the second time, not
/// by what was worked out on the first (nothing: it changed no road).
#[test]
fn unzoning_a_park_mends_the_junctions_by_the_path_it_cuts_back() {
    let mut w = World::new(WorldConfig { emergencies: false, society: false, landscape: crate::landscape::LandscapeParams::flat(), ..WorldConfig::test_town() });
    w.economy.treasury = 5_000_000.0;
    w.add_road(&[Vec2::new(-400.0, 0.0), Vec2::new(400.0, 0.0)], 1, 1);
    w.add_road(&[Vec2::new(-400.0, 220.0), Vec2::new(400.0, 220.0)], 1, 1);
    let ids = w.parcels.in_polygon(&crate::world::test_util::rect(-200.0, 8.0, 120.0, 50.0));
    w.paint_parcels(&ids, Some(LandUse::Park), None);
    w.implement();
    let back_gate = |w: &World| w.grounds_junctions().iter().filter(|j| j.kind == crate::walk::GroundsKind::Park).map(|j| j.pos).max_by(|a, b| a.y.total_cmp(&b.y)).expect("a gate");
    let gate = back_gate(&w);
    // Two streets crossing near where the path meets the park.
    let x = Vec2::new(gate.x + 45.0, gate.y + 45.0);
    let across = w.add_road(&[x - Vec2::new(0.0, 22.0), x + Vec2::new(0.0, 40.0)], 1, 1);
    w.add_road(&[x - Vec2::new(22.0, 0.0), x + Vec2::new(60.0, 0.0)], 1, 1);
    let gate = back_gate(&w);
    let path = w.add_path(&[Vec2::new(gate.x, 220.0), gate + Vec2::new(0.0, 20.0), gate]);
    assert_eq!(w.path_links.links.len(), 1, "the path is joined");
    // As an older city has it: the crossing is not a point of the street.
    let has_point = |w: &World| w.master.gestures[&across].points().iter().any(|p| p.distance(x) < 0.5);
    assert!(has_point(&w), "mended when built");
    if let Some(Gesture::Road { points, .. }) = w.master.gestures.get_mut(&across) {
        points.retain(|p| p.distance(x) >= 0.5);
    }
    w.rebuild_from_master();
    assert!(!has_point(&w) && w.path_links.links.len() == 1);
    let ids: Vec<usize> = (0..w.parcels.parcels.len()).filter(|&i| w.parcels.parcels[i].land_use == Some(LandUse::Park)).collect();
    w.paint_parcels(&ids, None, None);
    let laid = w.roads.version;
    implement_both_ways(&mut w, "the park unzoned").expect("zoning");
    assert_eq!(w.roads.version, laid + 1, "only the cut-back path changed a road");
    assert_eq!(w.master.gestures[&path].points().len(), 2, "the path is cut back");
    assert!(has_point(&w), "the crossing is mended");
}
