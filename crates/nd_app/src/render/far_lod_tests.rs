//! [r21-lod] The far version of building chunks.

use super::*;

/// A quad on the wall plane z = `z` facing +z, `w` by `h` round (x, y).
fn quad(m: &mut MeshData, x: f32, y: f32, z: f32, w: f32, h: f32) {
    let b = m.positions.len() as u32;
    for (dx, dy) in [(-0.5, -0.5), (0.5, -0.5), (0.5, 0.5), (-0.5, 0.5)] {
        m.positions.push([x + dx * w, y + dy * h, z]);
        m.normals.push([0.0, 0.0, 1.0]);
        m.colors.push([1.0; 4]);
        m.uvs.push([0.0; 2]);
        m.tangents.push([1.0, 0.0, 0.0, 1.0]);
    }
    m.indices.extend_from_slice(&[b, b + 1, b + 2, b, b + 2, b + 3]);
}

fn part(g: &mut Geometry, s: Surface) -> &mut MeshData {
    &mut g.parts[s.index()]
}

fn tris(parts: &[(Surface, MeshData)], s: Surface) -> usize {
    parts.iter().filter(|(x, _)| *x == s).map(|(_, m)| m.indices.len() / 3).sum()
}

/// A wall with a window (frame and pane decals) and a lit one, a rail
/// post and a lone frame-sized Matte panel with no pane on it.
fn wall() -> Geometry {
    let mut g = Geometry::default();
    quad(part(&mut g, Surface::Brick), 0.0, 5.0, 0.0, 10.0, 10.0);
    // Window 1: dark pane.
    quad(part(&mut g, Surface::Matte), 2.0, 4.0, nd_procgen::depth::FRAME, 1.44, 1.74);
    quad(part(&mut g, Surface::Glass), 2.0, 4.0, nd_procgen::depth::PANE, 1.2, 1.5);
    // Window 2: lit pane.
    quad(part(&mut g, Surface::Matte), -2.0, 4.0, nd_procgen::depth::FRAME, 1.44, 1.74);
    quad(part(&mut g, Surface::Glow), -2.0, 4.0, nd_procgen::depth::PANE, 1.2, 1.5);
    // A small post.
    quad(part(&mut g, Surface::Metal), 0.0, 1.0, 0.3, 0.05, 1.0);
    // A Matte panel with nothing in front of it.
    quad(part(&mut g, Surface::Matte), 4.0, 8.0, 0.02, 1.44, 1.74);
    g
}

#[test]
fn the_far_mesh_drops_frames_behind_panes_and_small_bits_and_keeps_walls_and_panes() {
    let (far, n) = simplify(&wall());
    assert_eq!(tris(&far, Surface::Brick), 2, "the wall");
    assert_eq!(tris(&far, Surface::Glass), 2, "the dark pane");
    assert_eq!(tris(&far, Surface::Glow), 0, "glow stays in the layer's own glow mesh");
    assert_eq!(tris(&far, Surface::Metal), 0, "the 5 cm post");
    assert_eq!(tris(&far, Surface::Matte), 2, "the panel with no pane stays, both frames go");
    assert_eq!((n.frames, n.small), (4, 2));
    // Vertices are compacted, attributes kept per vertex.
    for (_, m) in &far {
        assert_eq!(m.positions.len(), 4);
        assert_eq!(m.tangents.len(), m.positions.len());
        assert!(m.indices.iter().all(|&i| (i as usize) < m.positions.len()));
    }
}

#[test]
fn near_and_far_switch_at_the_same_distance_from_the_same_point_with_hysteresis() {
    for showing_far in [false, true] {
        let at = switch_at(showing_far);
        let (n, f) = (range(false, at), range(true, at));
        assert_eq!(n.end_margin, f.start_margin, "one ends where the other starts");
        assert!(n.end_margin.start == n.end_margin.end && f.start_margin.start == f.start_margin.end, "abrupt: no dither variants");
        assert!(!n.use_aabb && !f.use_aabb, "both measured to the cell centre (their origin)");
    }
    assert!(switch_at(true) < switch_at(false), "comes back nearer than it goes out");
    // A cell's centre is the middle of its chunks.
    let n = CELL_CHUNKS;
    assert_eq!(cell_of((0, 0)), cell_of((n - 1, n - 1)));
    assert_ne!(cell_of((n - 1, 0)), cell_of((n, 0)));
    assert_eq!(cell_of((-1, -1)), (-1, -1));
    let c = cell_centre(cell_of((n, 2 * n)));
    let half = CHUNK * n as f32 * 0.5;
    assert_eq!((c.x, c.z), (CHUNK * n as f32 + half, CHUNK * 2.0 * n as f32 + half));
}

#[test]
fn a_cell_merges_its_chunks_per_surface_around_its_centre() {
    let (a, _) = simplify(&wall());
    let mut g = Geometry::default();
    quad(part(&mut g, Surface::Brick), 130.0, 5.0, 0.0, 10.0, 10.0);
    let (b, _) = simplify(&g);
    let at = cell_centre((0, 0));
    let merged = merge(&[Arc::new(a), Arc::new(b)], at);
    let brick = merged.iter().find(|(s, _, _)| *s == Surface::Brick).expect("brick");
    assert_eq!(brick.2, 4, "both chunks' walls in one mesh");
    let Some(bevy::mesh::VertexAttributeValues::Float32x3(p)) = brick.1.attribute(Mesh::ATTRIBUTE_POSITION) else { panic!("positions") };
    assert!((p[0][0] - (-5.0 - at.x)).abs() < 1e-4, "local to the cell centre");
    assert_eq!(merged.len(), 3, "brick, glass and the bare panel");
}

/// The far mesh of the demo district: a good share smaller, every pane kept.
#[test]
fn the_demo_districts_far_mesh_is_smaller_and_keeps_its_panes() {
    let mut w = World::new(nd_sim::WorldConfig::default());
    nd_sim::scenarios::demo_district(&mut w);
    let lots: Vec<nd_sim::LotId> = w.lots.iter().filter(|(_, l)| l.usable() && l.building.is_none()).map(|(id, _)| id).collect();
    for lot in lots {
        w.build_on(lot);
        if let Some(b) = w.lots.get(lot).and_then(|l| l.building) {
            if w.buildings.get(b).is_some_and(|x| x.construction.is_some()) {
                w.finish_construction(b);
            }
        }
    }
    let kit = chunk_jobs::DrawKit { rules: nd_procgen::BuildingRules::default(), palette: nd_procgen::Palette::default() };
    let mut styles = StyleBook::default();
    styles.refresh(&w, &kit.rules);
    let ids: Vec<BuildingId> = w.buildings.keys().collect();
    let l = chunk_jobs::generate_layer(&w, kit.kit(), &styles, ((0, 0), chunk_jobs::Layer::Settled), &ids, &|| false).unwrap();
    let (far, n) = simplify(&l.geo);
    let base: usize = l.geo.iter().filter(|(s, _)| !s.is_glow()).map(|(_, m)| m.indices.len() / 3).sum();
    let kept: usize = far.iter().map(|(_, m)| m.indices.len() / 3).sum();
    assert_eq!(kept, n.kept);
    assert_eq!(base, n.kept + n.small + n.frames);
    eprintln!("demo district: base {base}, far {kept} ({:.0} %), small {}, frames {}", 100.0 * kept as f64 / base as f64, n.small, n.frames);
    assert!(kept * 10 < base * 9, "at least a tenth off");
    assert_eq!(tris(&far, Surface::Glass), l.geo.parts[Surface::Glass.index()].indices.len() / 3 - count_small(&l.geo.parts[Surface::Glass.index()]), "every pane bigger than the cut stays");
}

/// A settled layer hands its far mesh to its cell; a live layer keeps its
/// own far meshes; both put their base at the cell centre.
#[test]
fn a_settled_layer_gives_its_far_mesh_to_the_cell_and_a_live_layer_keeps_its_own() {
    if !far_on() {
        return;
    }
    let mut g = Geometry::default();
    quad(part(&mut g, Surface::Brick), 10.0, 5.0, 0.0, 10.0, 10.0);
    for layer in [chunk_jobs::Layer::Settled, chunk_jobs::Layer::Live] {
        let l = chunk_jobs::LayerGeo { key: ((0, 0), layer), geo: g.clone(), cells: Vec::new(), drawn: Vec::new(), sites: Default::default() };
        let r = chunk_jobs::ready(l, 0.0);
        assert_eq!(r.near_at, Some(cell_centre((0, 0))));
        match layer {
            chunk_jobs::Layer::Settled => {
                assert!(r.far.as_ref().is_some_and(|f| tris(f, Surface::Brick) == 2), "settled: far mesh for the cell");
                assert!(r.far_meshes.is_empty());
            }
            chunk_jobs::Layer::Live => {
                assert!(r.far.is_none());
                assert_eq!(r.far_meshes.len(), 1, "live: its own far mesh");
            }
        }
    }
}

fn count_small(m: &MeshData) -> usize {
    m.indices
        .chunks_exact(3)
        .filter(|t| {
            let [a, b, c] = [t[0], t[1], t[2]].map(|i| Vec3::from(m.positions[i as usize]));
            (b - a).cross(c - a).length() * 0.5 < MIN_AREA
        })
        .count()
}

/// `ND_PROBE_SAVE=<save.ron> cargo test ... far_lod_probe -- --ignored --nocapture`:
/// the far mesh over a whole saved city, per surface and by triangle size.
#[test]
#[ignore]
fn far_lod_probe() {
    let path = std::env::var("ND_PROBE_SAVE").expect("ND_PROBE_SAVE");
    let w = World::read_save(&path).expect("load");
    let kit = chunk_jobs::DrawKit { rules: nd_procgen::BuildingRules::default(), palette: nd_procgen::Palette::default() };
    let mut styles = StyleBook::default();
    styles.refresh(&w, &kit.rules);
    let mut groups: HashMap<chunk_jobs::LayerKey, Vec<BuildingId>> = HashMap::new();
    for id in w.buildings.keys() {
        if let Some(k) = chunk_jobs::building_layer(&w, id) {
            if k.1 == chunk_jobs::Layer::Settled {
                groups.entry(k).or_default().push(id);
            }
        }
    }
    let groups: Vec<_> = groups.into_iter().collect();
    let edges = [0.02f32, 0.05, 0.1, 0.2, 0.3, 0.5, 1.0, 2.0];
    let threads = 6;
    let per = groups.len().div_ceil(threads);
    let t = std::time::Instant::now();
    let results: Vec<(Vec<[usize; 10]>, FarCount, usize, f64)> = std::thread::scope(|s| {
        let hs: Vec<_> = groups
            .chunks(per)
            .map(|gs| {
                let (w, kit, styles) = (&w, &kit, &styles);
                s.spawn(move || {
                    let mut hist = vec![[0usize; 10]; Surface::ALL.len()];
                    let mut total = FarCount::default();
                    let mut base = 0;
                    let mut ms = 0.0;
                    for (k, ids) in gs {
                        let l = chunk_jobs::generate_layer(w, kit.kit(), styles, *k, ids, &|| false).unwrap();
                        for (s, m) in l.geo.iter() {
                            if s.is_glow() {
                                continue;
                            }
                            for tr in m.indices.chunks_exact(3) {
                                let [a, b, c] = [tr[0], tr[1], tr[2]].map(|i| Vec3::from(m.positions[i as usize]));
                                let area = (b - a).cross(c - a).length() * 0.5;
                                let bin = edges.iter().position(|e| area < *e).unwrap_or(edges.len());
                                hist[s.index()][bin] += 1;
                                base += 1;
                            }
                        }
                        let t0 = std::time::Instant::now();
                        let (_, n) = simplify(&l.geo);
                        ms += t0.elapsed().as_secs_f64() * 1000.0;
                        total.kept += n.kept;
                        total.small += n.small;
                        total.frames += n.frames;
                    }
                    (hist, total, base, ms)
                })
            })
            .collect();
        hs.into_iter().map(|h| h.join().unwrap()).collect()
    });
    let mut hist = vec![[0usize; 10]; Surface::ALL.len()];
    let (mut total, mut base, mut ms) = (FarCount::default(), 0, 0.0);
    for (h, n, b, m) in results {
        for (a, x) in hist.iter_mut().zip(h) {
            for i in 0..10 {
                a[i] += x[i];
            }
        }
        total.kept += n.kept;
        total.small += n.small;
        total.frames += n.frames;
        base += b;
        ms += m;
    }
    println!("settled layers {}, generated in {:.1} s", groups.len(), t.elapsed().as_secs_f32());
    println!("base non-glow triangles {base}; far kept {} ({:.1} %), small {} , frames {}; simplify {ms:.0} ms total", total.kept, 100.0 * total.kept as f64 / base as f64, total.small, total.frames);
    println!("triangle area bins (m2) < {edges:?}, rest");
    for (i, h) in hist.iter().enumerate() {
        let n: usize = h.iter().sum();
        if n > 0 {
            println!("{:>14?} {n:>9}  {:?}", Surface::ALL[i], h);
        }
    }
}

/// [r36-trees] (fix 3) A far cell's leaves keep their plant: the second UV
/// set moves with the positions (centre + plant = the tree's world x, z,
/// as the shader's `plant_of` reads it), and a leaf mesh, which carries
/// that set, never gets a weathering twin (it drew far parks as white
/// flecks); a wall's weathering channel is left as it is.
#[test]
fn a_far_cells_leaves_keep_their_plant_and_get_no_weathering_twin() {
    let mut g = Geometry::default();
    quad(part(&mut g, Surface::Leaves), 300.0, 5.0, 40.0, 2.0, 2.0);
    part(&mut g, Surface::Leaves).set_aux(0, [300.0, 40.0]);
    quad(part(&mut g, Surface::Brick), 310.0, 5.0, 40.0, 10.0, 10.0);
    part(&mut g, Surface::Brick).set_aux(0, [0.7, 0.2]);
    let (far, _) = simplify(&g);
    let at = cell_centre((0, 0));
    let merged = merge(&[Arc::new(far)], at);
    for (s, mesh, _) in &merged {
        let Some(bevy::mesh::VertexAttributeValues::Float32x2(aux)) = mesh.attribute(Mesh::ATTRIBUTE_UV_1) else { panic!("{s:?}: the second UV set") };
        match s {
            Surface::Leaves => {
                assert!(aux.iter().all(|a| (a[0] + at.x - 300.0).abs() < 1e-3 && (a[1] + at.z - 40.0).abs() < 1e-3), "plant local to the cell: {aux:?}");
                assert!(!super::weathering::wants_twin(*s, true), "leaves: no weathering twin");
            }
            Surface::Brick => {
                assert!(aux.iter().all(|a| *a == [0.7, 0.2]), "the weathering channel is not a place");
                assert!(super::weathering::wants_twin(*s, true));
            }
            _ => {}
        }
    }
}

/// [r43-light] Balconies and roof units cast as far as they are drawn on High,
/// and vehicles and people near the camera cast too: turned on and off by
/// distance and tier; on Low only by the vehicles beside you, and wherever a
/// cabin can be looked into its roof keeps the sun out.
#[test]
fn detail_vehicles_and_people_cast_shadows_near_the_camera() {
    use super::super::look::Quality;
    assert!(detail_shadow_reach(Quality::High) >= nd_procgen::DetailBand::Mid.range());
    assert!(mover_shadow_reach(Quality::High, MoverShadow::Vehicle) > 450.0);
    let casts = |tier: Quality, m: MoverShadow, x: f32| {
        let mut app = App::new();
        let mut stats = super::super::RenderStats::default();
        stats.graphics.tier = tier;
        app.insert_resource(stats).add_systems(Update, mover_shadows);
        app.world_mut().spawn((Camera3d::default(), GlobalTransform::IDENTITY));
        let e = app.world_mut().spawn((m, NotShadowCaster, InheritedVisibility::VISIBLE, GlobalTransform::from_xyz(x, 0.0, 0.0))).id();
        for _ in 0..8 {
            app.update();
        }
        let near = !app.world().entity(e).contains::<NotShadowCaster>();
        app.world_mut().entity_mut(e).insert(GlobalTransform::from_xyz(5000.0, 0.0, 0.0));
        for _ in 0..8 {
            app.update();
        }
        assert!(app.world().entity(e).contains::<NotShadowCaster>(), "off again far away");
        near
    };
    assert!(casts(Quality::High, MoverShadow::Vehicle, 450.0));
    assert!(casts(Quality::High, MoverShadow::Person, 100.0) && !casts(Quality::High, MoverShadow::Person, 300.0));
    assert!(casts(Quality::Medium, MoverShadow::Vehicle, 200.0) && !casts(Quality::Medium, MoverShadow::Vehicle, 450.0));
    assert!(casts(Quality::Low, MoverShadow::Vehicle, 20.0) && !casts(Quality::Low, MoverShadow::Vehicle, 100.0));
    assert!(!casts(Quality::Low, MoverShadow::Person, 5.0));
    for q in [Quality::Low, Quality::Medium, Quality::High] {
        let close = super::super::close_cars::reach(q);
        assert!(close >= 12.0 && mover_shadow_reach(q, MoverShadow::Vehicle) > close, "{q:?}");
    }
}
