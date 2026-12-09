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

/// [r34-trees] The ways' cleared corridors: a point is inside when it is
/// within a way's corridor (carriageway and pavements,
/// `Segment::corridor_half_width`) and [`nd_sim::vegetation::ROAD_MARGIN`]
/// more, plus `extra`. Binned like [`NearWays`]. The wild trees and the
/// scrub stood back 40 m from every way before (Harvey 2026-12-03: "making
/// roads removes too many trees").
pub(super) struct Corridors {
    cell: f32,
    origin: SVec2,
    cols: i32,
    bins: Vec<Vec<(SVec2, SVec2, f32)>>,
}

impl Corridors {
    pub(super) fn new(roads: &nd_sim::RoadNetwork, extra: f32, half_size: f32) -> Self {
        let cell = 32.0;
        let pad = 40.0;
        let origin = SVec2::splat(-half_size - pad);
        let cols = ((half_size + pad) * 2.0 / cell).ceil() as i32 + 1;
        let mut me = Self { cell, origin, cols, bins: vec![Vec::new(); (cols * cols) as usize] };
        for (sid, seg) in roads.alive_segments() {
            let clear = seg.corridor_half_width() + nd_sim::vegetation::ROAD_MARGIN + extra;
            let (a, b) = roads.segment_points(sid);
            let (c0, r0) = me.cell_of(a.min(b) - SVec2::splat(clear));
            let (c1, r1) = me.cell_of(a.max(b) + SVec2::splat(clear));
            for r in r0.max(0)..=r1.min(cols - 1) {
                for c in c0.max(0)..=c1.min(cols - 1) {
                    me.bins[(r * cols + c) as usize].push((a, b, clear));
                }
            }
        }
        me
    }

    fn cell_of(&self, p: SVec2) -> (i32, i32) {
        (((p.x - self.origin.x) / self.cell).floor() as i32, ((p.y - self.origin.y) / self.cell).floor() as i32)
    }

    pub(super) fn inside(&self, p: SVec2) -> bool {
        let (c, r) = self.cell_of(p);
        if c < 0 || r < 0 || c >= self.cols || r >= self.cols {
            return false;
        }
        self.bins[(r * self.cols + c) as usize].iter().any(|&(a, b, clear)| nd_sim::roads::project_on_segment(p, a, b).1.distance(p) < clear)
    }
}

/// Rocks, scrub and dead trees on the open ground: off every way's
/// corridor ([`Corridors`]) and every built lot and paved ground. Rebuilt
/// when roads, lots or the trees' losses change, since they push it back.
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
    mut cleared_key: Local<(u64, u64, u64)>,
    mut placed: Local<Option<(u64, Vec<nd_procgen::terrain::forest::TreeSpot>)>>,
) {
    let _t = crate::frame_stats::span("sync_scatter");
    let w = &sim.world;
    // [r31-island] The cleared ground's key, read again only when the city
    // on screen changed. [r33-fixes] (r31 review (p)) Changed in what the
    // cleared ground depends on (`cleared_ground_stamp`, a few counters),
    // not on every batch: the key visits every lot.
    let stamp = w.cleared_ground_stamp();
    if cleared_key.0 != stamp || cleared_key.1 == 0 {
        *cleared_key = (stamp, w.cleared_ground_key() | 1, w.wild_clear_key());
    }
    // [r25-site2] And the land: a tile bought on a real place leaves the
    // roads as they were, and its forest and scrub must still be grown.
    // [r31-island] (PT31-1) And the ground cleared for what is built
    // outside the zones: an airfield, a port, a car park put down.
    // [r34-trees] With the built lots, the dials and the trees' losses
    // (`wild_clear_key`): a new house redraws only the forest's tiles
    // round it from the plants already placed; the scatter and the
    // placement are redone when the ways, zones, land, paved ground or
    // losses change.
    let signature = (w.roads.version, w.zones.len(), w.landscape.version(), cleared_key.1 ^ cleared_key.2, w.ground.version());
    if state.scatter_signature == Some(signature) && !assets.palette_changed && !sim.full_rebuild {
        return;
    }
    state.scatter_signature = Some(signature);
    let place_sig = {
        let mut h = DefaultHasher::new();
        (w.roads.version, w.zones.len(), w.landscape.version(), cleared_key.1, w.ground.version(), w.vegetation.stamp()).hash(&mut h);
        h.finish()
    };
    let replace = placed.as_ref().is_none_or(|(sig, _)| *sig != place_sig) || assets.palette_changed || sim.full_rebuild;
    let cfg = terrain_config(w);
    // [r34-trees] Streets, paths and the railway clear their corridors and
    // a margin (`Corridors`): a 40 m strip before.
    let ways = Corridors::new(&w.roads, 0.0, cfg.half_size);
    // Zone polygons with bounding boxes so most samples skip the point test.
    // [r31-island] (PT31-1) With the ground of every large paved facility
    // (an airfield's whole field, a port, a yard, a car park, a stadium):
    // no tree or rock through the tarmac, from the day its site starts.
    let cleared = w.cleared_ground();
    // [r34-trees] A zone no longer clears its trees: a lot keeps them until
    // something is built, and a built lot draws the ones its development
    // kept (`buildings::kept_wild_trees`). So the open ground's plants keep
    // off built lots and the paved ground; the zones stay first in the
    // list, for the forest's thinning near the city.
    let boxed = |poly: &'_ [SVec2]| {
        let lo = poly.iter().copied().fold(SVec2::splat(f32::MAX), SVec2::min);
        let hi = poly.iter().copied().fold(SVec2::splat(f32::MIN), SVec2::max);
        (lo, hi)
    };
    // The zones, then the paved ground (the scatter of rocks and scrub
    // keeps off whole zones as before; the forest only off the paved).
    let zones: Vec<(SVec2, SVec2, &[SVec2])> = w
        .zones
        .values()
        .map(|z| z.polygon.as_slice())
        .chain(cleared.iter().map(|p| p.as_slice()))
        .filter(|poly| !poly.is_empty())
        .map(|poly| {
            let (lo, hi) = boxed(poly);
            (lo, hi, poly)
        })
        .collect();
    let zone_bins = ZoneBins::new(&zones, cfg.half_size, 0.0);
    let n_zones = w.zones.values().filter(|z| !z.polygon.is_empty()).count();
    let inside = |bins: &ZoneBins, list: &[(SVec2, SVec2, &[SVec2])], from: usize, p: SVec2| {
        bins.at(p).iter().filter(|&&i| i as usize >= from).any(|&i| {
            let (lo, hi, poly) = &list[i as usize];
            p.x >= lo.x && p.x <= hi.x && p.y >= lo.y && p.y <= hi.y && nd_sim::zoning::point_in_polygon(p, poly)
        })
    };
    // The forest's ground: off the water, the felled ground, the paved
    // ground and the ways' corridors (the built lots are taken off below).
    let clear = |p: SVec2| {
        // Nothing grows in the water or on the wet sand.
        if !w.landscape.is_flat() && w.landscape.water_distance(p) < 6.0 {
            return false;
        }
        // Felled ground stays open (burnt trees stand as snags).
        if w.tree_loss(p) == Some(nd_sim::vegetation::TreeLoss::Felled) {
            return false;
        }
        if inside(&zone_bins, &zones, n_zones, p) {
            return false;
        }
        !ways.inside(p)
    };
    if replace {
        // Rocks, scrub and the odd lone tree: off the zones too.
        despawn_all(&mut commands, &existing);
        let scatter_clear = |p: SVec2| clear(p) && !inside(&zone_bins, &zones, 0, p);
        let mut geo = scatter_nature(&cfg, &assets.palette, w.config.seed, &scatter_clear);
        nd_procgen::climate::snow_cover(&mut geo, assets.palette.snow);
        spawn_geometry(&mut commands, &mut meshes, &mats, &geo, ScatterTag);
        *placed = Some((place_sig, place_forest(w, &assets.palette, &cfg, &clear)));
    }
    // [r19-wild] The forests, groves and lone trees over the same open land,
    // off the built lots: they draw the trees they kept themselves.
    let built = w.built_lot_outlines();
    let lots: Vec<(SVec2, SVec2, &[SVec2])> = built
        .iter()
        .map(|poly| {
            let (lo, hi) = boxed(poly);
            (lo, hi, poly.as_slice())
        })
        .collect();
    let lot_bins = ZoneBins::new(&lots, cfg.half_size, 0.0);
    let spots: Vec<nd_procgen::terrain::forest::TreeSpot> = placed.as_ref().map_or(Vec::new(), |(_, v)| v.iter().filter(|s| !inside(&lot_bins, &lots, 0, s.p)).copied().collect());
    let redo_all = assets.palette_changed || sim.full_rebuild;
    stats.forest = spawn_forest(&mut commands, &mut meshes, &mats, &assets.palette, &spots, &tiles, redo_all);
}

/// [r19-wild] Plant the open land's forests (`nd_procgen::terrain::forest`)
/// where `clear` lets them grow; burnt ground's trees as snags.
fn place_forest(w: &World, palette: &nd_procgen::palette::Palette, cfg: &TerrainConfig, clear: &dyn Fn(SVec2) -> bool) -> Vec<nd_procgen::terrain::forest::TreeSpot> {
    use nd_procgen::terrain::forest::{forest_spots, ForestField, ForestInput};
    let _t = crate::frame_stats::span("forest_place");
    // [r25-site] A real site's forests are its tree cover.
    let field = ForestField::new(w.config.seed, palette.flora)
        .with_preserves(super::wildlife::preserve_outlines(w))
        .with_cover(w.landscape.site_cover_fn(), nd_procgen::terrain::forest::site_tree_cap(w.landscape.land_half()));
    // [r34-trees] The forest no longer thins near the city: it thinned by
    // half within 110 m of every way and round every zone, so a suburb
    // drawn into a wood stood in a half-felled one (a dense block keeps
    // few of its lot's trees instead, `World::keep_trees_share`).
    let never = |_: SVec2| false;
    let flat = w.landscape.is_flat();
    let hills = nd_procgen::flat_height(cfg);
    // [r25-site] Heights from the site's low ground: what grows "up high"
    // is high above the valley floor, not above the sea.
    let base = w.landscape.base_level();
    let ground = |p: SVec2| if flat { (hills(p), 1e4) } else { (w.landscape.height(p) - base, w.landscape.water_distance(p)) };
    // Each plant stands at its own ground height (not lifted vertex by
    // vertex afterwards like the scatter: the tiles' bounds must be right
    // for culling and the distance bands, and a trunk stays upright).
    let draw_y = |p: SVec2| if flat { hills(p) } else { w.ground_height(p) };
    let inp = ForestInput { half: cfg.half_size - 20.0, ground: &ground, draw_y: &draw_y, clear, near_city: &never };
    let mut spots = forest_spots(&field, w.config.seed, &inp);
    // [r34-trees] Burnt ground (`World::burn_trees`): its trees stand as
    // charred snags, a little lower; its bushes are gone.
    if !w.vegetation.clearings.is_empty() {
        spots.retain_mut(|s| {
            if w.tree_loss(s.p) != Some(nd_sim::vegetation::TreeLoss::Burnt) {
                return true;
            }
            if s.species == nd_procgen::trees::Species::Bush {
                return false;
            }
            s.species = nd_procgen::trees::Species::Dead;
            s.h *= 0.8;
            s.burnt = true;
            true
        });
    }
    spots
}

/// [r19-wild] The zones' bounding boxes binned on a coarse grid (each
/// zone in every cell its box, grown by `margin`, touches), so the
/// scatter's and the forest's per-point zone tests look at a few zones, not
/// all of them: a road or zone change in a big city rebuilt the scatter and
/// forest in ~215 ms (every candidate point tested every zone's box).
pub(super) struct ZoneBins {
    cell: f32,
    origin: SVec2,
    cols: i32,
    bins: Vec<Vec<u32>>,
}

impl ZoneBins {
    pub(super) fn new(zones: &[(SVec2, SVec2, &[SVec2])], half_size: f32, margin: f32) -> Self {
        let cell = 64.0;
        let origin = SVec2::splat(-half_size - margin - cell);
        let cols = ((half_size + margin + cell) * 2.0 / cell).ceil() as i32 + 1;
        let mut me = Self { cell, origin, cols, bins: vec![Vec::new(); (cols * cols) as usize] };
        for (i, (lo, hi, _)) in zones.iter().enumerate() {
            let (c0, r0) = me.cell_of(*lo - SVec2::splat(margin));
            let (c1, r1) = me.cell_of(*hi + SVec2::splat(margin));
            for r in r0.max(0)..=r1.min(cols - 1) {
                for c in c0.max(0)..=c1.min(cols - 1) {
                    me.bins[(r * cols + c) as usize].push(i as u32);
                }
            }
        }
        me
    }

    fn cell_of(&self, p: SVec2) -> (i32, i32) {
        (((p.x - self.origin.x) / self.cell).floor() as i32, ((p.y - self.origin.y) / self.cell).floor() as i32)
    }

    /// The zones whose grown box may hold `p` (a superset).
    pub(super) fn at(&self, p: SVec2) -> &[u32] {
        let (c, r) = self.cell_of(p);
        if c < 0 || r < 0 || c >= self.cols || r >= self.cols {
            return &[];
        }
        &self.bins[(r * self.cols + c) as usize]
    }
}

/// [r19-wild] Forest tiles: each tile's plants in full detail within
/// [`FOREST_NEAR`] of the camera and as a few-triangle silhouette beyond.
const FOREST_TILE: f32 = 240.0;
const FOREST_NEAR: f32 = 300.0;
/// [r19-wild] The full trees' reach at Nature detail Low.
const FOREST_NEAR_LOW: f32 = 160.0;
const FOREST_FADE: f32 = 80.0;
/// [r19-wild] Far silhouettes are batched FOREST_GROUP x FOREST_GROUP tiles
/// (960 m) to a mesh: a wide view drew one far mesh per 240 m tile (95 in
/// Harvey's new city). A group splits back into its tiles' own far meshes
/// only near the camera, where some of its tiles show their full trees.
const FOREST_GROUP: i32 = 4;

/// [r19-wild] What a forest mesh is: a tile's full trees, a tile's far
/// silhouettes, or a group of tiles' far silhouettes.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum ForestPart {
    Near,
    Far,
    Group,
}

/// [r19-wild] A forest mesh: its tile (or group) and a hash of its plants,
/// so a road that clears a few trees rebuilds only the tiles (and the one
/// group) it touched. Not a `ScatterTag`: its plants are drawn at their
/// ground height already.
#[derive(Component)]
pub(super) struct ForestTile {
    key: (i32, i32),
    hash: u64,
    part: ForestPart,
    /// Its triangles (for `status.render.forest.drawn`).
    tris: u32,
}

/// [r19-wild] Each vertex's plant (its x and z) per layer of a geometry,
/// for the cutaway's whole-plant test (`cutaway::cut_plant`).
type PlantCenters = HashMap<(nd_procgen::Lod, Surface), Vec<[f32; 2]>>;

/// [r19-wild] Draw plants into a geometry with `draw`, noting each new
/// vertex's plant; then the climate's snow.
fn draw_plants<'a>(spots: impl Iterator<Item = &'a nd_procgen::terrain::forest::TreeSpot>, snow: f32, draw: impl Fn(&mut Geometry, &nd_procgen::terrain::forest::TreeSpot)) -> (Geometry, PlantCenters) {
    let (mut g, mut centers) = (Geometry::default(), PlantCenters::new());
    for s in spots {
        draw(&mut g, s);
        for (lod, surf, data) in geometry_layers(&g) {
            centers.entry((lod, surf)).or_default().resize(data.positions.len(), [s.p.x, s.p.y]);
        }
    }
    nd_procgen::climate::snow_cover(&mut g, snow);
    (g, centers)
}

/// [r19-wild] A forest layer's mesh, with its plants' centres as the
/// second UV set (forest materials do not weather, so the set is free).
fn forest_mesh(data: &MeshData, tangents: bool, centers: Option<&Vec<[f32; 2]>>) -> Mesh {
    let mut mesh = to_mesh(data, tangents);
    if let Some(c) = centers.filter(|c| c.len() == data.positions.len() && !c.is_empty()) {
        mesh.insert_attribute(Mesh::ATTRIBUTE_UV_1, c.clone());
    }
    mesh
}

fn forest_group(k: (i32, i32)) -> (i32, i32) {
    (k.0.div_euclid(FOREST_GROUP), k.1.div_euclid(FOREST_GROUP))
}

/// [r19-wild] The LOD distance from the camera to a square (its ground
/// distance, with the camera's height counting 0.8).
fn forest_dist(cam: Vec3, lo: SVec2, size: f32) -> f32 {
    let q = SVec2::new(cam.x, cam.z).clamp(lo, lo + SVec2::splat(size));
    (SVec2::new(cam.x, cam.z).distance(q).powi(2) + (cam.y.max(0.0) * 0.8).powi(2)).sqrt()
}

/// [r19-wild] Which forest meshes show: a tile's full trees within the near
/// reach of the camera (measured to the tile's square, with a little
/// hysteresis), its own silhouettes beyond that while its group is split,
/// and a whole group's batched silhouettes while none of its tiles is near.
/// Nature detail (Settings, Graphics) Off hides it all; Low shortens the
/// full trees' reach. (Done here rather than with a `VisibilityRange`: the
/// near tiles under one were dropped from the main pass while still casting
/// shadows.) Per frame this is a distance per mesh entity (~0.01 ms).
pub(super) fn forest_lod(camera: Query<&GlobalTransform, With<crate::camera::OrbitCamera>>, lighting: Res<Lighting>, mut tiles: Query<(&ForestTile, &mut Visibility, &ViewVisibility)>, mut stats: ResMut<RenderStats>) {
    let _t = crate::frame_stats::span("forest_lod");
    let Some(cam) = camera.iter().next().map(|t| t.translation()) else { return };
    let detail = lighting.nature;
    let near_r = if detail == NatureDetail::Low { FOREST_NEAR_LOW } else { FOREST_NEAR };
    let group_size = FOREST_TILE * FOREST_GROUP as f32;
    // A group splits while any tile of it may show its full trees.
    let split = |g: (i32, i32)| forest_dist(cam, SVec2::new(g.0 as f32, g.1 as f32) * group_size, group_size) < near_r + FOREST_FADE;
    let (mut items, mut tris) = (0, 0);
    for (t, mut vis, seen) in tiles.iter_mut() {
        if seen.get() {
            items += 1;
            tris += t.tris as usize;
        }
        let show = detail != NatureDetail::Off
            && match t.part {
                ForestPart::Group => !split(t.key),
                part => {
                    let d = forest_dist(cam, SVec2::new(t.key.0 as f32, t.key.1 as f32) * FOREST_TILE, FOREST_TILE);
                    // A near tile stays shown out to NEAR + FADE once shown
                    // (no flicker at the edge); the silhouettes show from
                    // NEAR out while the group is split.
                    let shown = *vis != Visibility::Hidden;
                    if part == ForestPart::Near {
                        d < if shown { near_r + FOREST_FADE } else { near_r }
                    } else {
                        d >= near_r && split(forest_group(t.key))
                    }
                }
            };
        vis.set_if_neq(if show { Visibility::Inherited } else { Visibility::Hidden });
    }
    stats.nature_drawn[0] = items;
    stats.nature_drawn[1] = tris;
}

/// [r19-wild] Spawn the placed plants by tile, near and far; tiles whose
/// plants are unchanged are kept. Returns (plants, near triangles, far
/// triangles, tiles).
fn spawn_forest(
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    mats: &Materials,
    palette: &nd_procgen::palette::Palette,
    spots: &[nd_procgen::terrain::forest::TreeSpot],
    existing: &Query<(Entity, &ForestTile)>,
    redo_all: bool,
) -> [usize; 4] {
    use nd_procgen::terrain::forest::{draw_tree, draw_tree_far, TreeSpot};
    let _t = crate::frame_stats::span("sync_forest");
    let _tm = crate::frame_stats::span("forest_tiles");
    let mut tiles: HashMap<(i32, i32), Vec<TreeSpot>> = HashMap::new();
    for s in spots {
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
    // The groups' hashes: their tiles' in order.
    let mut group_tiles: HashMap<(i32, i32), Vec<(i32, i32)>> = HashMap::new();
    for k in tiles.keys() {
        group_tiles.entry(forest_group(*k)).or_default().push(*k);
    }
    let group_hashes: HashMap<(i32, i32), u64> = group_tiles
        .iter_mut()
        .map(|(g, ks)| {
            ks.sort_unstable();
            let mut h = DefaultHasher::new();
            for k in ks.iter() {
                (k, hashes[k]).hash(&mut h);
            }
            (*g, h.finish())
        })
        .collect();
    // Keep the tiles and groups that are unchanged; drop the rest.
    let (mut kept, mut kept_groups): (HashSet<(i32, i32)>, HashSet<(i32, i32)>) = (HashSet::new(), HashSet::new());
    for (e, t) in existing.iter() {
        let (now, set) = if t.part == ForestPart::Group { (group_hashes.get(&t.key), &mut kept_groups) } else { (hashes.get(&t.key), &mut kept) };
        if !redo_all && now == Some(&t.hash) {
            set.insert(t.key);
        } else {
            commands.entity(e).despawn();
        }
    }
    let mut todo: Vec<(i32, i32)> = tiles.keys().copied().filter(|k| !kept.contains(k)).collect();
    todo.sort_unstable();
    let mut todo_groups: Vec<(i32, i32)> = group_tiles.keys().copied().filter(|g| !kept_groups.contains(g)).collect();
    todo_groups.sort_unstable();
    // Build the tiles' meshes (and the changed groups' far meshes) on a few threads.
    type Built = Vec<((i32, i32), (Geometry, PlantCenters), (Geometry, PlantCenters))>;
    type BuiltGroups = Vec<((i32, i32), (Geometry, PlantCenters))>;
    let threads = std::thread::available_parallelism().map_or(1, |t| t.get()).clamp(1, 6);
    let build = |keys: &[(i32, i32)]| -> Built {
        keys.iter()
            .map(|k| {
                let near = draw_plants(tiles[k].iter(), palette.snow, |g, s| draw_tree(g, palette, s));
                let far = draw_plants(tiles[k].iter(), palette.snow, |g, s| draw_tree_far(g, palette, s));
                (*k, near, far)
            })
            .collect()
    };
    let build_groups = |keys: &[(i32, i32)]| -> BuiltGroups {
        keys.iter().map(|g| (*g, draw_plants(group_tiles[g].iter().flat_map(|k| tiles[k].iter()), palette.snow, |g, s| draw_tree_far(g, palette, s)))).collect()
    };
    let (built, built_groups): (Built, BuiltGroups) = if todo.len() < 4 || threads == 1 {
        (build(&todo), build_groups(&todo_groups))
    } else {
        let per = todo.len().div_ceil(threads);
        let per_g = todo_groups.len().div_ceil(threads).max(1);
        std::thread::scope(|sc| {
            let parts: Vec<_> = todo.chunks(per).map(|c| sc.spawn(move || build(c))).collect();
            let gparts: Vec<_> = todo_groups.chunks(per_g).map(|c| sc.spawn(move || build_groups(c))).collect();
            (parts.into_iter().flat_map(|h| h.join().expect("forest tiles")).collect(), gparts.into_iter().flat_map(|h| h.join().expect("forest groups")).collect())
        })
    };
    for (key, (near, near_c), (far, far_c)) in &built {
        let tag = |part: ForestPart, data: &MeshData| ForestTile { key: *key, hash: hashes[key], part, tris: (data.indices.len() / 3) as u32 };
        for (lod, s, data) in geometry_layers(near) {
            // The limbs (near detail) only under the crowns' own band.
            let mut e = commands.spawn((Mesh3d(meshes.add(forest_mesh(data, true, near_c.get(&(lod, s))))), MeshMaterial3d(mats.surface(s)), Transform::IDENTITY, tag(ForestPart::Near, data), Visibility::Hidden));
            if lod != nd_procgen::Lod::Base {
                e.insert(detail_range(lod));
            }
        }
        for (lod, s, data) in geometry_layers(far) {
            commands.spawn((Mesh3d(meshes.add(forest_mesh(data, false, far_c.get(&(lod, s))))), MeshMaterial3d(mats.surface(s)), Transform::IDENTITY, tag(ForestPart::Far, data), Visibility::Hidden, NotShadowCaster));
        }
    }
    for (g, (far, far_c)) in &built_groups {
        for (lod, s, data) in geometry_layers(far) {
            let tag = ForestTile { key: *g, hash: group_hashes[g], part: ForestPart::Group, tris: (data.indices.len() / 3) as u32 };
            commands.spawn((Mesh3d(meshes.add(forest_mesh(data, false, far_c.get(&(lod, s))))), MeshMaterial3d(mats.surface(s)), Transform::IDENTITY, tag, Visibility::Inherited, NotShadowCaster));
        }
    }
    // Triangles: an estimate from the plants (the kept tiles are not rebuilt).
    let (mut near_tris, mut far_tris) = (0, 0);
    for s in spots {
        let (n, f) = nd_procgen::terrain::forest::triangles_of(s.species);
        near_tris += n;
        far_tris += f;
    }
    [spots.len(), near_tris, far_tris, tiles.len()]
}

#[cfg(test)]
mod forest_lod_tests {
    use super::*;

    #[test]
    fn groups_cover_their_tiles_on_both_sides_of_zero() {
        assert_eq!(forest_group((0, 0)), (0, 0));
        assert_eq!(forest_group((3, 3)), (0, 0));
        assert_eq!(forest_group((4, -1)), (1, -1));
        assert_eq!(forest_group((-4, -5)), (-1, -2));
    }

    #[test]
    fn a_tile_near_enough_for_full_trees_always_splits_its_group() {
        // A group is no nearer than any of its tiles, so whenever a tile may
        // show its full trees its group is split and the batched group mesh
        // is hidden (no silhouettes over the full trees).
        let group_size = FOREST_TILE * FOREST_GROUP as f32;
        for &(cx, cy, cz) in &[(10.0, 50.0, 10.0), (-700.0, 120.0, 333.0), (1500.0, 260.0, -80.0)] {
            let cam = Vec3::new(cx, cy, cz);
            for i in -8..8 {
                for j in -8..8 {
                    let d = forest_dist(cam, SVec2::new(i as f32, j as f32) * FOREST_TILE, FOREST_TILE);
                    let g = forest_group((i, j));
                    let dg = forest_dist(cam, SVec2::new(g.0 as f32, g.1 as f32) * group_size, group_size);
                    assert!(dg <= d + 1e-3, "group {g:?} farther than its tile ({i}, {j})");
                }
            }
        }
    }

    #[test]
    fn nature_detail_reads_its_labels() {
        for n in NatureDetail::ALL {
            assert_eq!(NatureDetail::parse(n.label()), Some(n));
        }
        assert_eq!(NatureDetail::parse(" low "), Some(NatureDetail::Low));
        assert_eq!(NatureDetail::parse("medium"), None);
        assert_eq!(NatureDetail::default(), NatureDetail::Full);
    }
}
