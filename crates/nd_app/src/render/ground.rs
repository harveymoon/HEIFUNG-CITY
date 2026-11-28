//! The terrain of the old flat map and the open-ground scatter.
//!
//! [refactor/app] Split out of `render.rs`.

use super::*;

pub(super) fn sync_terrain(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    sim: Res<Sim>,
    assets: Res<GameAssets>,
    mats: Res<Materials>,
    existing: Query<Entity, With<TerrainTag>>,
    mut ways: Local<Vec<(SVec2, SVec2, f32)>>,
    mut pits: Local<u64>,
) {
    let _t = crate::frame_stats::span("sync_terrain");
    // A landscape's ground is drawn by `sync_landscape`.
    if !sim.world.landscape.is_flat() {
        return;
    }
    // The hills are levelled along the ways running out of the city.
    let now = far::far_ways(&sim.world);
    // [p2-look] The strip mines' pits are cut out of it.
    let holes_key = nd_procgen::holes::holes_key(&sim.world);
    if !existing.is_empty() && !assets.palette_changed && !sim.full_rebuild && *ways == now && holes_key == *pits {
        return;
    }
    *pits = holes_key;
    *ways = now;
    despawn_all(&mut commands, &existing);
    let mut data = build_terrain(&terrain_config(&sim.world), &assets.palette);
    nd_procgen::holes::cut_holes(&mut data, &nd_procgen::holes::ground_holes(&sim.world));
    commands.spawn((Mesh3d(meshes.add(to_mesh(&data, true))), MeshMaterial3d(mats.surface(Surface::Dirt)), Transform::IDENTITY, TerrainTag));
}

/// Open ground within `reach` metres of a way, answered from a coarse grid.
/// The scatter pass asks about ~40k sample points, and the network can hold
/// thousands of segments, so a linear nearest-segment scan per sample was a
/// visible hitch on every implement. Each segment is binned into every cell
/// its reach-expanded bounding box touches, so a query only looks in its own
/// cell.
pub(super) struct NearWays {
    pub(super) cell: f32,
    pub(super) reach: f32,
    pub(super) origin: SVec2,
    pub(super) cols: i32,
    pub(super) rows: i32,
    pub(super) bins: Vec<Vec<(SVec2, SVec2)>>,
}

impl NearWays {
    pub(super) fn new(roads: &nd_sim::RoadNetwork, reach: f32, half_size: f32, keep: impl Fn(&nd_sim::Segment) -> bool) -> Self {
        let cell = reach;
        let origin = SVec2::splat(-half_size - reach);
        let cols = ((half_size + reach) * 2.0 / cell).ceil() as i32 + 1;
        let mut me = Self { cell, reach, origin, cols, rows: cols, bins: vec![Vec::new(); (cols * cols) as usize] };
        for (sid, seg) in roads.alive_segments() {
            if !keep(seg) {
                continue;
            }
            let (a, b) = roads.segment_points(sid);
            let lo = a.min(b) - SVec2::splat(reach);
            let hi = a.max(b) + SVec2::splat(reach);
            let (c0, r0) = me.cell_of(lo);
            let (c1, r1) = me.cell_of(hi);
            for r in r0.max(0)..=r1.min(me.rows - 1) {
                for c in c0.max(0)..=c1.min(me.cols - 1) {
                    me.bins[(r * me.cols + c) as usize].push((a, b));
                }
            }
        }
        me
    }

    pub(super) fn cell_of(&self, p: SVec2) -> (i32, i32) {
        (((p.x - self.origin.x) / self.cell).floor() as i32, ((p.y - self.origin.y) / self.cell).floor() as i32)
    }

    pub(super) fn near(&self, p: SVec2) -> bool {
        let (c, r) = self.cell_of(p);
        if c < 0 || r < 0 || c >= self.cols || r >= self.rows {
            return false;
        }
        self.bins[(r * self.cols + c) as usize].iter().any(|&(a, b)| nd_sim::roads::project_on_segment(p, a, b).1.distance(p) < self.reach)
    }
}

/// Rocks, scrub and dead trees on the open ground: everything at least 40 m
/// from any road or track and outside every zone. Rebuilt when roads or
/// zones change, since both push the scrub back.
pub(super) fn sync_scatter(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    sim: Res<Sim>,
    assets: Res<GameAssets>,
    mats: Res<Materials>,
    mut state: ResMut<RenderState>,
    existing: Query<Entity, With<ScatterTag>>,
    mut stats: ResMut<RenderStats>,
    tiles: Query<(Entity, &ForestTile)>,
) {
    let _t = crate::frame_stats::span("sync_scatter");
    let w = &sim.world;
    let signature = (w.roads.version, w.zones.len());
    if state.scatter_signature == Some(signature) && !assets.palette_changed && !sim.full_rebuild {
        return;
    }
    state.scatter_signature = Some(signature);
    despawn_all(&mut commands, &existing);
    let cfg = terrain_config(w);
    const REACH: f32 = 40.0;
    // Streets and paths keep the scrub back, and so does the railway; the
    // network's own nearest queries treat them separately, so bin them all.
    let ways = NearWays::new(&w.roads, REACH, cfg.half_size, |_| true);
    // Zone polygons with bounding boxes so most samples skip the point test.
    let zones: Vec<(SVec2, SVec2, &[SVec2])> = w
        .zones
        .values()
        .filter(|z| !z.polygon.is_empty())
        .map(|z| {
            let lo = z.polygon.iter().copied().fold(SVec2::splat(f32::MAX), SVec2::min);
            let hi = z.polygon.iter().copied().fold(SVec2::splat(f32::MIN), SVec2::max);
            (lo, hi, z.polygon.as_slice())
        })
        .collect();
    let clear = |p: SVec2| {
        // Nothing grows in the water or on the wet sand.
        if !w.landscape.is_flat() && w.landscape.water_distance(p) < 6.0 {
            return false;
        }
        if zones.iter().any(|(lo, hi, poly)| p.x >= lo.x && p.x <= hi.x && p.y >= lo.y && p.y <= hi.y && nd_sim::zoning::point_in_polygon(p, poly)) {
            return false;
        }
        !ways.near(p)
    };
    let mut geo = scatter_nature(&cfg, &assets.palette, w.config.seed, &clear);
    nd_procgen::climate::snow_cover(&mut geo, assets.palette.snow);
    spawn_geometry(&mut commands, &mut meshes, &mats, &geo, ScatterTag);
    // [r19-wild] The forests, groves and lone trees over the same open land.
    let redo_all = assets.palette_changed || sim.full_rebuild;
    stats.forest = spawn_forest(&mut commands, &mut meshes, &mats, w, &assets.palette, &cfg, &zones, &clear, &tiles, redo_all);
}

/// [r19-wild] Forest tiles: each tile's plants in full detail within
/// [`FOREST_NEAR`] of the camera and as a few-triangle silhouette beyond.
const FOREST_TILE: f32 = 240.0;
const FOREST_NEAR: f32 = 300.0;
const FOREST_FADE: f32 = 80.0;
/// The forest thins within this of a road or a zone.
const FOREST_CITY: f32 = 110.0;

/// [r19-wild] A forest tile's mesh: its tile and a hash of its plants, so
/// a road that clears a few trees rebuilds only the tiles it touched. Not a
/// `ScatterTag`: its plants are drawn at their ground height already.
#[derive(Component)]
pub(super) struct ForestTile {
    key: (i32, i32),
    hash: u64,
    /// The full-detail mesh (else the far silhouettes).
    near: bool,
}

/// [r19-wild] Each forest tile shows its full trees within [`FOREST_NEAR`]
/// of the camera (measured to the tile's square, with a little hysteresis)
/// and its silhouettes beyond. (Done here rather than with a
/// `VisibilityRange`: the near tiles under one were dropped from the main
/// pass while still casting shadows.)
pub(super) fn forest_lod(camera: Query<&GlobalTransform, With<crate::camera::OrbitCamera>>, mut tiles: Query<(&ForestTile, &mut Visibility)>) {
    let Some(cam) = camera.iter().next().map(|t| t.translation()) else { return };
    for (t, mut vis) in tiles.iter_mut() {
        let lo = SVec2::new(t.key.0 as f32, t.key.1 as f32) * FOREST_TILE;
        let q = SVec2::new(cam.x, cam.z).clamp(lo, lo + SVec2::splat(FOREST_TILE));
        let d = (SVec2::new(cam.x, cam.z).distance(q).powi(2) + (cam.y.max(0.0) * 0.8).powi(2)).sqrt();
        // A near tile stays shown out to NEAR + FADE once shown (no flicker
        // at the edge); the silhouettes show from NEAR out.
        let shown = *vis != Visibility::Hidden;
        let show = if t.near { d < if shown { FOREST_NEAR + FOREST_FADE } else { FOREST_NEAR } } else { d >= FOREST_NEAR };
        vis.set_if_neq(if show { Visibility::Inherited } else { Visibility::Hidden });
    }
}

/// [r19-wild] Plant the open land's forests (`nd_procgen::terrain::forest`)
/// and spawn them by tile, near and far; tiles whose plants are unchanged
/// are kept. Returns (plants, near triangles, far triangles, tiles).
#[allow(clippy::too_many_arguments)]
fn spawn_forest(
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    mats: &Materials,
    w: &World,
    palette: &nd_procgen::palette::Palette,
    cfg: &TerrainConfig,
    zones: &[(SVec2, SVec2, &[SVec2])],
    clear: &dyn Fn(SVec2) -> bool,
    existing: &Query<(Entity, &ForestTile)>,
    redo_all: bool,
) -> [usize; 4] {
    use nd_procgen::terrain::forest::{draw_tree, draw_tree_far, forest_spots, ForestField, ForestInput, TreeSpot};
    let _t = crate::frame_stats::span("sync_forest");
    let field = ForestField::new(w.config.seed, palette.flora).with_preserves(super::wildlife::preserve_outlines(w));
    let near_ways = NearWays::new(&w.roads, FOREST_CITY, cfg.half_size, |_| true);
    let near_city = |p: SVec2| near_ways.near(p) || zones.iter().any(|(lo, hi, _)| p.x >= lo.x - FOREST_CITY * 0.5 && p.x <= hi.x + FOREST_CITY * 0.5 && p.y >= lo.y - FOREST_CITY * 0.5 && p.y <= hi.y + FOREST_CITY * 0.5);
    let flat = w.landscape.is_flat();
    let hills = nd_procgen::flat_height(cfg);
    let ground = |p: SVec2| if flat { (hills(p), 1e4) } else { (w.landscape.height(p), w.landscape.water_distance(p)) };
    // Each plant stands at its own ground height (not lifted vertex by
    // vertex afterwards like the scatter: the tiles' bounds must be right
    // for culling and the distance bands, and a trunk stays upright).
    let draw_y = |p: SVec2| if flat { hills(p) } else { w.ground_height(p) };
    let inp = ForestInput { half: cfg.half_size - 20.0, ground: &ground, draw_y: &draw_y, clear, near_city: &near_city };
    let spots = forest_spots(&field, w.config.seed, &inp);
    let mut tiles: HashMap<(i32, i32), Vec<TreeSpot>> = HashMap::new();
    for s in &spots {
        tiles.entry(((s.p.x / FOREST_TILE).floor() as i32, (s.p.y / FOREST_TILE).floor() as i32)).or_default().push(*s);
    }
    let tile_hash = |v: &[TreeSpot]| {
        let mut h = DefaultHasher::new();
        for s in v {
            (s.p.x.to_bits(), s.p.y.to_bits(), s.y.to_bits(), s.h.to_bits()).hash(&mut h);
        }
        h.finish()
    };
    let hashes: HashMap<(i32, i32), u64> = tiles.iter().map(|(k, v)| (*k, tile_hash(v))).collect();
    // Keep the tiles that are unchanged; drop the rest.
    let mut kept: HashSet<(i32, i32)> = HashSet::new();
    for (e, t) in existing.iter() {
        if !redo_all && hashes.get(&t.key) == Some(&t.hash) {
            kept.insert(t.key);
        } else {
            commands.entity(e).despawn();
        }
    }
    let mut todo: Vec<(i32, i32)> = tiles.keys().copied().filter(|k| !kept.contains(k)).collect();
    todo.sort_unstable();
    // Build the tiles' meshes on a few threads.
    let threads = std::thread::available_parallelism().map_or(1, |t| t.get()).clamp(1, 6);
    let build = |keys: &[(i32, i32)]| -> Vec<((i32, i32), Geometry, Geometry)> {
        keys.iter()
            .map(|k| {
                let (mut near, mut far) = (Geometry::default(), Geometry::default());
                for s in &tiles[k] {
                    draw_tree(&mut near, palette, s);
                    draw_tree_far(&mut far, palette, s);
                }
                nd_procgen::climate::snow_cover(&mut near, palette.snow);
                nd_procgen::climate::snow_cover(&mut far, palette.snow);
                (*k, near, far)
            })
            .collect()
    };
    let built: Vec<((i32, i32), Geometry, Geometry)> = if todo.len() < 4 || threads == 1 {
        build(&todo)
    } else {
        let per = todo.len().div_ceil(threads);
        std::thread::scope(|sc| {
            let parts: Vec<_> = todo.chunks(per).map(|c| sc.spawn(move || build(c))).collect();
            parts.into_iter().flat_map(|h| h.join().expect("forest tiles")).collect()
        })
    };
    for (key, near, far) in &built {
        let tag = |near: bool| ForestTile { key: *key, hash: hashes[key], near };
        for (lod, s, data) in geometry_layers(near) {
            // The limbs (near detail) only under the crowns' own band.
            let mut e = commands.spawn((Mesh3d(meshes.add(to_mesh(data, true))), MeshMaterial3d(mats.surface(s)), Transform::IDENTITY, tag(true), Visibility::Hidden));
            if lod != nd_procgen::Lod::Base {
                e.insert(detail_range(lod));
            }
        }
        for (_, s, data) in geometry_layers(far) {
            commands.spawn((Mesh3d(meshes.add(to_mesh(data, false))), MeshMaterial3d(mats.surface(s)), Transform::IDENTITY, tag(false), Visibility::Inherited, NotShadowCaster));
        }
    }
    // Triangles: an estimate from the plants (the kept tiles are not rebuilt).
    let (mut near_tris, mut far_tris) = (0, 0);
    for s in &spots {
        let (n, f) = nd_procgen::terrain::forest::triangles_of(s.species);
        near_tris += n;
        far_tris += f;
    }
    [spots.len(), near_tris, far_tris, tiles.len()]
}
