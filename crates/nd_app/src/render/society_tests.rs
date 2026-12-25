//! [r11-adopt-frames] Skid row and the trash drawn by cell, on the pool.

use super::*;
use bevy::tasks::AsyncComputeTaskPool;

/// The demo district built out, every building's bins overflowing (a
/// step apiece by building), a camp on the pavement and a van at the kerb.
fn city() -> World {
    let mut w = World::new(nd_sim::WorldConfig::default());
    nd_sim::scenarios::demo_district(&mut w);
    let mut lots: Vec<nd_sim::LotId> = w.lots.iter().filter(|(_, l)| l.usable() && l.building.is_none()).map(|(id, _)| id).collect();
    lots.sort();
    for lot in lots {
        w.build_on(lot);
        if let Some(b) = w.lots.get(lot).and_then(|l| l.building) {
            if w.buildings.get(b).is_some_and(|x| x.construction.is_some()) {
                w.finish_construction(b);
            }
        }
    }
    let ids: Vec<BuildingId> = w.buildings.keys().collect();
    for (i, id) in ids.into_iter().enumerate() {
        let bin = nd_sim::trash::Bin { stored: 100.0 + (i % 5) as f32 * 40.0, capacity: 100.0, ..Default::default() };
        w.society.trash.bins.insert(id, bin);
    }
    let lot = w.lots.values().find(|l| l.usable()).expect("a lot").clone();
    w.society.homeless.camps.push(nd_sim::homeless::Camp { id: 1, pos: lot.entrance(), dir: SVec2::X, lot: None, out: lot.front_dir, sidewalk: true, households: Vec::new(), people: 5, founded: 0, under: false });
    w.drain_events();
    w
}

/// The cells drawn from scratch, as the renderer has them after a full draw.
fn drawn_all(w: &World) -> (HashMap<ChunkKey, (Option<u64>, Vec<Entity>)>, HashMap<u64, Arc<Geometry>>) {
    let items = society_items(w);
    let hashes = cell_hashes(&items);
    let work = cells_to_draw(&HashMap::new(), items, &hashes, &HashMap::new());
    let mut pieces = HashMap::new();
    let mut cells = HashMap::new();
    for d in draw_cells(w, &nd_procgen::Palette::default(), &work, &|| false).expect("not halted") {
        pieces.extend(d.built);
        cells.insert(d.cell, (Some(d.hash), Vec::new()));
    }
    (cells, pieces)
}

#[test]
fn a_bin_crossing_a_step_redraws_only_its_cell() {
    let mut w = city();
    let (cells, pieces) = drawn_all(&w);
    assert!(cells.len() > 1, "the district spans several cells: {}", cells.len());
    // Nothing changed: nothing to draw.
    let items = society_items(&w);
    let hashes = cell_hashes(&items);
    assert!(cells_to_draw(&cells, items, &hashes, &pieces).is_empty());
    // One bin fills a step further.
    let (&id, _) = w.society.trash.bins.iter().next().expect("a bin");
    let before = overflow_step(w.society.trash.bins[&id].overflow());
    w.society.trash.bins.get_mut(&id).unwrap().stored += 200.0;
    assert_ne!(overflow_step(w.society.trash.bins[&id].overflow()), before);
    let items = society_items(&w);
    let hashes = cell_hashes(&items);
    let work = cells_to_draw(&cells, items, &hashes, &pieces);
    assert_eq!(work.len(), 1, "only its cell");
    // Only the changed pile is built again: the rest come from the cache.
    let fresh: Vec<u64> = work[0].pieces.iter().filter(|p| p.2.is_none()).map(|p| p.0).collect();
    assert_eq!(fresh.len(), 1, "one piece built again");
}

#[test]
fn a_cell_from_cached_pieces_is_the_cell_built_afresh() {
    let w = city();
    let pal = nd_procgen::Palette::default();
    let (_, pieces) = drawn_all(&w);
    let items = society_items(&w);
    let hashes = cell_hashes(&items);
    let fresh = cells_to_draw(&HashMap::new(), items.clone(), &hashes, &HashMap::new());
    let cached = cells_to_draw(&HashMap::new(), items.clone(), &hashes, &pieces);
    assert!(cached.iter().all(|c| c.pieces.iter().all(|p| p.2.is_some())), "every piece cached");
    for (a, b) in fresh.iter().zip(&cached) {
        let (ga, gb) = (cell_geometry(&w, &pal, a).0, cell_geometry(&w, &pal, b).0);
        // As the whole-city path drew it: the cell's pieces built in order and merged.
        let mut whole = Geometry::default();
        for (cell, _, piece) in &items {
            if *cell == a.cell {
                whole.append(&build_piece(&w, piece, &pal));
            }
        }
        for g in [&ga, &gb] {
            assert_eq!(g.parts.len(), whole.parts.len());
            for (p, q) in g.parts.iter().zip(&whole.parts) {
                assert_eq!(p.positions, q.positions);
                assert_eq!(p.indices, q.indices);
                assert_eq!(p.colors, q.colors);
            }
        }
    }
}

#[test]
fn a_job_on_the_pool_draws_what_the_main_thread_draws() {
    AsyncComputeTaskPool::get_or_init(bevy::tasks::TaskPool::default);
    let core = crate::sim_thread::SimCore::new(city());
    let pal = nd_procgen::Palette::default();
    let items = society_items(&core);
    let hashes = cell_hashes(&items);
    let work = cells_to_draw(&HashMap::new(), items.clone(), &hashes, &HashMap::new());
    let here = draw_cells(&core, &pal, &work, &|| false).expect("not halted");
    let work2 = cells_to_draw(&HashMap::new(), items, &hashes, &HashMap::new());
    let p2 = pal.clone();
    let mut job = CellJob::start(core.lend(), move |w, halt| draw_cells(w, &p2, &work2, halt));
    while !job.finished() {
        std::thread::yield_now();
    }
    let there = job.take().expect("not recalled");
    assert_eq!(here.len(), there.len());
    for (a, b) in here.iter().zip(&there) {
        assert_eq!((a.cell, a.hash), (b.cell, b.hash));
        assert_eq!(a.meshes.len(), b.meshes.len());
        for (a, b) in a.meshes.iter().zip(&b.meshes) {
            assert_eq!((a.surface, a.lod, a.at), (b.surface, b.lod, b.at));
            assert_eq!(a.mesh.count_vertices(), b.mesh.count_vertices());
            assert_eq!(format!("{:?}", a.mesh.attribute(Mesh::ATTRIBUTE_POSITION)), format!("{:?}", b.mesh.attribute(Mesh::ATTRIBUTE_POSITION)));
        }
    }
}

#[test]
fn a_recalled_job_gives_up() {
    AsyncComputeTaskPool::get_or_init(bevy::tasks::TaskPool::default);
    let mut core = crate::sim_thread::SimCore::new(city());
    let pal = nd_procgen::Palette::default();
    let items = society_items(&core);
    let hashes = cell_hashes(&items);
    let work = cells_to_draw(&HashMap::new(), items, &hashes, &HashMap::new());
    let gate = Arc::new(std::sync::Barrier::new(2));
    let g2 = gate.clone();
    let mut job = CellJob::start(core.lend(), move |w, halt| {
        g2.wait();
        // Held until the edit below has recalled the lease.
        while !halt() {
            std::thread::yield_now();
        }
        draw_cells(w, &pal, &work, halt)
    });
    gate.wait();
    core.grant_treasury(1.0);
    while !job.finished() {
        std::thread::yield_now();
    }
    assert!(job.take().is_none(), "an edit recalls the job");
}

/// [r19-flags] Flag 33: an RV at the kerb under a raised road stays on
/// the ground; its side under the deck was pulled up to the deck (each
/// vertex went on the topmost surface).
#[test]
fn an_rv_under_a_viaduct_stays_on_the_ground() {
    use nd_sim::{roads::RoadKind, Gesture};
    let mut w = World::new(nd_sim::WorldConfig { society: false, emergencies: false, ..nd_sim::WorldConfig::default() });
    assert!(!w.landscape.is_flat());
    // A dry stretch of land near the middle for a viaduct 9 m up.
    let y = (-30..30)
        .map(|k| k as f32 * 20.0)
        .find(|&y| (-14..=14).all(|k| !w.landscape.is_water(SVec2::new(k as f32 * 40.0, y))))
        .expect("dry land");
    let mut pts = vec![SVec2::new(-560.0, y)];
    let mut levels = vec![0.0];
    for k in -10..=10 {
        pts.push(SVec2::new(k as f32 * 40.0, y));
        levels.push(9.0);
    }
    pts.push(SVec2::new(560.0, y));
    levels.push(0.0);
    w.project = None;
    w.add_gesture(Gesture::Road { points: pts, lanes_fwd: 1, lanes_bwd: 1, curved: false, kind: RoadKind::Street, elevation: levels, car_only: None });
    w.implement();
    // Half under the deck's edge, parked along it.
    let sid = w.roads.nearest_where(SVec2::new(0.0, y), |s| s.viaduct).expect("the viaduct").0;
    let edge = w.roads.segment(sid).half_width();
    let pos = SVec2::new(0.0, y + edge + 0.3);
    let ground = w.ground_height(pos);
    let deck = w.surface_height(SVec2::new(0.0, y));
    assert!(deck > ground + 6.0, "a raised deck: {deck} over {ground}");
    let g = build_piece(&w, &Piece::Rv { pos, heading: 0.0, camper: true, seed: 3, abandoned: false }, &nd_procgen::Palette::default());
    let top = g.parts.iter().flat_map(|p| p.positions.iter()).map(|p| p[1]).fold(f32::MIN, f32::max);
    assert!(top < ground + 4.5, "the camper stands on the ground ({ground}), its top at {top} (deck {deck})");
}

/// [r46-estates] However full the bins of an estate's blocks, nothing of the
/// heaps lies in the way of its gate, or within 3 m to either side of it: not
/// where bike racks to both sides of the doors leave them only the plots'
/// corners, and the gate is at one.
#[test]
fn no_trash_lies_by_an_estates_gate() {
    use nd_sim::districts::ResidentialSpec::{Kowloon, Lantern};
    use nd_sim::housing::BlockPlan;
    let at = |x: f32, y: f32| SVec2::new(x, y);
    let plans = [(BlockPlan::Walkup, Lantern), (BlockPlan::Slab, Kowloon), (BlockPlan::Tower, Kowloon)];
    let mut gates = [0; 3];
    for (k, seed) in (0..3).flat_map(|k| (0..3).map(move |seed| (k, seed))) {
        let (plan, spec) = plans[k];
        let mut w = World::new(nd_sim::WorldConfig { landscape: nd_sim::LandscapeParams::flat(), ..Default::default() });
        for (a, b) in [((-70.0, -50.0), (70.0, -50.0)), ((-70.0, 50.0), (70.0, 50.0)), ((-70.0, -50.0), (-70.0, 50.0)), ((70.0, -50.0), (70.0, 50.0))] {
            w.add_road(&[at(a.0, a.1), at(b.0, b.1)], 1, 1);
        }
        let block = |g: f32| vec![at(-70.0 + g, -50.0 + g), at(70.0 - g, -50.0 + g), at(70.0 - g, 50.0 - g), at(-70.0 + g, 50.0 - g)];
        w.add_zone(block(7.0), nd_sim::LandUse::Residential);
        let d = w.create_district(Some("Jade Bay".into())).unwrap();
        w.paint_district_polygon(&block(0.0), d).unwrap();
        w.set_district_policy(d, nd_sim::world::PolicyChange { residential: Some(Some(spec)), ..Default::default() }).unwrap();
        let Ok(id) = w.force_housing(&nd_sim::world::HousingOrder { plan: Some(plan), seed, ..Default::default() }) else { continue };
        w.finish_housing(id, u8::MAX);
        let blocks: Vec<BuildingId> = w.estate.housing[id].blocks.iter().filter_map(|b| b.building).collect();
        for b in blocks {
            w.society.trash.bins.insert(b, nd_sim::trash::Bin { stored: 200.0, capacity: 100.0, ..Default::default() });
            let lot = &w.lots[w.buildings[b].lot];
            let (front, door) = (lot.front_edge[1] - lot.front_edge[0], lot.entrance() + lot.front_dir);
            let along = front.normalize();
            for off in [1.0, -1.0].map(|q| q * (front.length() * 0.28).min(5.0)) {
                let rack = nd_sim::bike_parking::BikeRack { kind: nd_sim::bike_parking::RackKind::Loop, pos: door + along * off, along, capacity: 4, used: 0, building: Some(b), row: 0 };
                let key = u64::MAX - w.vehicles.bikes.racks.len() as u64;
                w.vehicles.bikes.racks.insert(key, rack);
            }
        }
        let strips = super::super::streets::gate_strips(&w);
        gates[k] += strips.len();
        let e = &w.estate.housing[id];
        for s in &strips {
            let across = (s.b - s.a).normalize();
            for (side, end) in [(-1.0, s.a), (1.0, s.b)] {
                assert!(s.gap(end + across * side * 2.9) < 0.0, "3 m to the side of the opening");
            }
            assert!(s.gap(e.gate[0]) < 0.0 && s.gap(e.gate[0] + e.blocks[0].facing * 3.0) < 0.0, "and all the sidewalk before it");
        }
        for (_, _, piece) in society_items(&w).iter().filter(|p| matches!(p.2, Piece::Pile { .. })) {
            let g = build_piece(&w, piece, &nd_procgen::Palette::default());
            for p in g.parts.iter().flat_map(|m| &m.positions) {
                let gap = strips.iter().map(|s| s.gap(at(p[0], p[2]))).fold(f32::MAX, f32::min);
                assert!(gap > 0.0, "{plan:?} {seed}: trash {:.1} m from the opening of {}", gap + 3.0, e.name);
            }
        }
    }
    assert!(gates.iter().all(|n| *n > 0), "gates of walk-ups, slabs and towers: {gates:?}");
}
