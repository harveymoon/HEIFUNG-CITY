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
    mut images: ResMut<Assets<Image>>,
    mut weather_mats: ResMut<Assets<super::weathering::WeatherMaterial>>,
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
    if existing.is_empty() || assets.palette_changed || sim.full_rebuild {
        super::weathering::LandPictures::of(&super::landscape::wild_map(&sim.world, &assets.palette)).lay(&mats, &mut images, &mut weather_mats);
    }
    despawn_all(&mut commands, &existing);
    let mut data = build_terrain(&terrain_config(&sim.world), &assets.palette);
    nd_procgen::holes::cut_holes(&mut data, &nd_procgen::holes::ground_holes(&sim.world));
    // [r36-tex] Wearing the ground's blend of texture sets, as the
    // landscape's tiles do.
    commands.spawn((Mesh3d(meshes.add(to_mesh(&data, true))), MeshMaterial3d(mats.surface(Surface::Dirt)), Transform::IDENTITY, TerrainTag, super::weathering::Weathered(Surface::Dirt), super::weathering::LandGround));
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
    extra: f32,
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
        let mut me = Self { extra, cell, origin, cols, bins: vec![Vec::new(); (cols * cols) as usize] };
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
        // [r41-rail] (third pass) And the near track where it is bent out
        // round an island platform (`RoadNetwork::rail_bends`), up to 2.6 m
        // past the line's corridor: a tree stood on its ballast by dc2's
        // Clinic Station.
        let half = nd_sim::roads::RAIL_HALF_WIDTH * 0.6 + nd_sim::vegetation::ROAD_MARGIN + extra;
        for bend in &roads.rail_bends {
            let track: Vec<SVec2> = bend.line.iter().map(|&p| p + bend.side * (nd_sim::rail::TRACK_OFFSET + nd_sim::rail::bend_shift(std::slice::from_ref(bend), p, bend.side))).collect();
            for w in track.windows(2) {
                let (a, b) = (w[0], w[1]);
                let (c0, r0) = me.cell_of(a.min(b) - SVec2::splat(half));
                let (c1, r1) = me.cell_of(a.max(b) + SVec2::splat(half));
                for r in r0.max(0)..=r1.min(cols - 1) {
                    for c in c0.max(0)..=c1.min(cols - 1) {
                        me.bins[(r * cols + c) as usize].push((a, b, half));
                    }
                }
            }
        }
        me
    }

    fn cell_of(&self, p: SVec2) -> (i32, i32) {
        (((p.x - self.origin.x) / self.cell).floor() as i32, ((p.y - self.origin.y) / self.cell).floor() as i32)
    }

    /// The meters from `p` to the edge of each corridor near it, less than
    /// none inside.
    fn edges(&self, p: SVec2) -> impl Iterator<Item = f32> + '_ {
        let (c, r) = self.cell_of(p);
        let on = c >= 0 && r >= 0 && c < self.cols && r < self.cols;
        let bin = if on { self.bins[(r * self.cols + c) as usize].as_slice() } else { &[] };
        bin.iter().map(move |&(a, b, clear)| nd_sim::roads::project_on_segment(p, a, b).1.distance(p) - clear)
    }

    /// The corridors in the squares over `lo`..`hi`, by square (some twice).
    pub(super) fn near(&self, lo: SVec2, hi: SVec2) -> impl Iterator<Item = &(SVec2, SVec2, f32)> + '_ {
        let ((c0, r0), (c1, r1)) = (self.cell_of(lo), self.cell_of(hi));
        let on = move |v: std::ops::RangeInclusive<i32>| (*v.start()).max(0)..=(*v.end()).min(self.cols - 1);
        on(r0..=r1).flat_map(move |r| on(c0..=c1).flat_map(move |c| &self.bins[(r * self.cols + c) as usize]))
    }

    pub(super) fn inside(&self, p: SVec2) -> bool {
        self.edges(p).any(|d| d < 0.0)
    }

    /// [r42-look] How far `p` stands from the ways' cleared ground (without
    /// the `extra`), meters: less than none on it, and told only as far off
    /// as the `extra` reaches (`f32::MAX` where no way is that near).
    pub(super) fn room(&self, p: SVec2) -> f32 {
        self.edges(p).fold(f32::MAX, f32::min) + self.extra
    }
}

/// [r34-trees] (fix pass) The open land's forest as placed, by tile, the
/// lots it keeps off and what is shown, kept between frames so a new house
/// refilters only the tiles under the lots that changed (every new building
/// refiltered the whole forest and rehashed every tile before: 1.7 ms a
/// batch on average and spikes of 50 ms on DC2 growing at 1024x).
#[derive(Default)]
pub(super) struct ForestState {
    place_sig: Option<u64>,
    placed: HashMap<(i32, i32), Vec<nd_procgen::terrain::forest::TreeSpot>>,
    lots_key: Option<u64>,
    /// The lots the forest keeps off: their box and a hash of their outline.
    free: HashMap<nd_sim::LotId, (SVec2, SVec2, u64)>,
    shown: HashMap<(i32, i32), Vec<nd_procgen::terrain::forest::TreeSpot>>,
    /// [r35-burn] The lost-trees cells (`World::tree_loss`) the placement
    /// stands for, the (store version, day) they were read at, and a count
    /// bumped when ground grows back (the forest is placed again then).
    lost: HashMap<(i32, i32), nd_sim::vegetation::TreeLoss>,
    lost_seen: Option<(u64, u64)>,
    regrown: u64,
    /// The scatter's key of the lost ground, and the game hour it was read:
    /// while a fire burns the scatter follows it once an hour.
    scatter_loss: (u64, u64),
}

/// [r35-burn] The lost-trees cells as the forest reads them: the store's
/// cells whose trees have not grown back.
fn lost_cells(w: &World) -> HashMap<(i32, i32), nd_sim::vegetation::TreeLoss> {
    let day = w.clock.day();
    w.vegetation
        .cells()
        .filter(|(_, l)| nd_sim::vegetation::Vegetation::fresh(*l, day) > nd_sim::vegetation::TREES_BACK)
        .map(|(c, l)| (c, l.kind))
        .collect()
}

/// [r35-burn] Newly lost cells applied to a placed forest, as
/// `forest_spots` would place them (the map's cap on plants aside): on
/// burnt ground a tree stands as a snag and a bush is gone, on felled
/// ground nothing stands. The tiles touched go into `dirty`.
fn lose_placed(placed: &mut HashMap<(i32, i32), Vec<nd_procgen::terrain::forest::TreeSpot>>, cells: &[((i32, i32), nd_sim::vegetation::TreeLoss)], dirty: &mut HashSet<(i32, i32)>) {
    use nd_sim::vegetation::{loss_cell, TreeLoss, LOSS_CELL};
    let kinds: HashMap<(i32, i32), TreeLoss> = cells.iter().copied().collect();
    let mut tiles = HashSet::new();
    for (c, _) in cells {
        let lo = SVec2::new(c.0 as f32, c.1 as f32) * LOSS_CELL;
        tiles_over(lo, lo + SVec2::splat(LOSS_CELL), &mut tiles);
    }
    for t in tiles {
        let Some(v) = placed.get_mut(&t) else { continue };
        let n = v.len();
        let mut changed = false;
        v.retain_mut(|s| match kinds.get(&loss_cell(s.p)) {
            None => true,
            Some(TreeLoss::Felled) => false,
            // [r36-trees] The placement's own rule (`forest::burn_spot`).
            Some(TreeLoss::Burnt) => {
                let was = s.burnt;
                let stands = nd_procgen::terrain::forest::burn_spot(s);
                changed |= stands && !was;
                stands
            }
        });
        if changed || v.len() != n {
            dirty.insert(t);
        }
    }
}

/// [r43-land] Set the placed plants on the squares of ground `boxes` at the
/// height the ground has there now; the tiles where one moved go into `dirty`.
fn reseat(placed: &mut HashMap<(i32, i32), Vec<nd_procgen::terrain::forest::TreeSpot>>, boxes: &[(SVec2, SVec2)], height: &dyn Fn(SVec2) -> f32, dirty: &mut HashSet<(i32, i32)>) {
    for &(lo, hi) in boxes {
        let mut tiles = HashSet::new();
        tiles_over(lo, hi, &mut tiles);
        for t in tiles {
            for s in placed.get_mut(&t).into_iter().flatten().filter(|s| s.p.cmpge(lo).all() && s.p.cmple(hi).all()) {
                let y = height(s.p);
                if y != s.y {
                    s.y = y;
                    dirty.insert(t);
                }
            }
        }
    }
}

fn forest_tile_of(p: SVec2) -> (i32, i32) {
    ((p.x / FOREST_TILE).floor() as i32, (p.y / FOREST_TILE).floor() as i32)
}

/// The forest tiles a box touches.
fn tiles_over(lo: SVec2, hi: SVec2, out: &mut HashSet<(i32, i32)>) {
    let (a, b) = (forest_tile_of(lo), forest_tile_of(hi));
    for i in a.0..=b.0 {
        for j in a.1..=b.1 {
            out.insert((i, j));
        }
    }
}

pub(super) fn poly_box(poly: &[SVec2]) -> (SVec2, SVec2) {
    let lo = poly.iter().copied().fold(SVec2::splat(f32::MAX), SVec2::min);
    let hi = poly.iter().copied().fold(SVec2::splat(f32::MIN), SVec2::max);
    (lo, hi)
}

/// Rocks, scrub and dead trees on the open ground: off every way's
/// corridor ([`Corridors`]), every zone and paved ground; the forests,
/// groves and lone trees off the ways, the paved ground and the lots that
/// do not hold their wild trees (`World::wild_free_lots`). The scatter is
/// rebuilt when roads, zones, land or paved ground change; the forest is
/// placed again when those or the trees' losses change, and refiltered
/// tile by tile when lots change.
#[allow(clippy::too_many_arguments)]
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
    mut land: ResMut<super::landscape::LandscapeRender>,
    mut forest: Local<ForestState>,
    mut models: Local<ForestModels>,
) {
    let _t = crate::frame_stats::span("sync_scatter");
    let w = &sim.world;
    let cleared = land.cleared_key(w);
    // [r43-land] Ground drawn again (a gully filled under something new):
    // the trees standing there go with it.
    let regraded = std::mem::take(&mut land.regraded);
    // [r25-site2] And the land: a tile bought on a real place leaves the
    // roads as they were, and its forest and scrub must still be grown.
    // [r31-island] (PT31-1) And the ground cleared for what is built
    // outside the zones: an airfield, a port, a car park put down.
    // [r35-burn] The lost trees (`World::tree_loss`, one store): the cells
    // newly burnt or felled are applied to the placed forest tile by tile
    // (a fire spreads every few ticks; placing the whole forest again took
    // 10-15 ms each time); ground growing back places it again (a day's
    // step at most). The scatter (rocks, scrub, lone trees) keeps off lost
    // ground too, scattered again at once, or once a game hour while a
    // fire burns.
    let day = w.clock.day();
    let mut newly_lost: Vec<((i32, i32), nd_sim::vegetation::TreeLoss)> = Vec::new();
    if forest.lost_seen != Some((w.vegetation.version(), day)) {
        forest.lost_seen = Some((w.vegetation.version(), day));
        let now = lost_cells(w);
        if forest.lost.iter().any(|(c, k)| now.get(c) != Some(k)) {
            forest.regrown += 1;
        } else {
            newly_lost = now.iter().filter(|(c, _)| !forest.lost.contains_key(*c)).map(|(c, k)| (*c, *k)).collect();
            newly_lost.sort_unstable_by_key(|x| x.0);
        }
        forest.lost = now;
    }
    let hour = w.clock.tick / 60;
    if forest.scatter_loss.1 != hour || !w.wild.burning() {
        let mut keys: Vec<_> = forest.lost.iter().map(|(c, k)| (*c, *k as u8)).collect();
        keys.sort_unstable();
        let mut h = DefaultHasher::new();
        keys.hash(&mut h);
        forest.scatter_loss = (if keys.is_empty() { 0 } else { h.finish() }, hour);
    }
    let base = (w.roads.version, w.zones.len(), w.landscape.version(), cleared, w.ground.version());
    let signature = (base.0, base.1, base.2, base.3 ^ forest.scatter_loss.0, base.4);
    // [r34-trees] The forest also follows the lots it keeps off.
    let place_sig = {
        let mut h = DefaultHasher::new();
        (base, forest.regrown).hash(&mut h);
        h.finish()
    };
    let lots_key = w.wild_lots_key();
    let redo_all = assets.palette_changed || super::first_build::fresh(&sim, super::first_build::Turn::Scatter);
    let rescatter = redo_all || state.scatter_signature != Some(signature);
    let replace = redo_all || forest.place_sig != Some(place_sig);
    if !rescatter && !replace && forest.lots_key == Some(lots_key) && newly_lost.is_empty() && regraded.is_empty() {
        return;
    }
    state.scatter_signature = Some(signature);
    let cfg = terrain_config(w);
    // The ways, zones and paved ground are read only to scatter or place
    // again (a new house only refilters the forest's tiles under it).
    if rescatter || replace {
        // [r34-trees] Streets, paths and the railway clear their corridors and
        // a margin (`Corridors`): a 40 m strip before.
        let ways = Corridors::new(&w.roads, 0.0, cfg.half_size);
        // [r31-island] (PT31-1) The ground of every large paved facility (an
        // airfield's whole field, a port, a yard, a car park, a stadium): no
        // tree or rock through the tarmac, from the day its site starts.
        let cleared = w.cleared_ground();
        // The zones (for the scatter: rocks and scrub keep off whole zones as
        // before), then the paved ground (for both). Bounding boxes so most
        // samples skip the point test.
        let zones: Vec<(SVec2, SVec2, &[SVec2])> = w
            .zones
            .values()
            .map(|z| z.polygon.as_slice())
            .chain(cleared.iter().map(|p| p.as_slice()))
            .filter(|poly| !poly.is_empty())
            .map(|poly| {
                let (lo, hi) = poly_box(poly);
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
        // The open ground: off the water, the paved ground and the ways.
        let open = |p: SVec2| {
            // Nothing grows in the water or on the wet sand.
            if !w.landscape.is_flat() && w.landscape.water_distance(p) < 6.0 {
                return false;
            }
            !inside(&zone_bins, &zones, n_zones, p) && !ways.inside(p)
        };
        if rescatter {
            // Rocks, scrub and the odd lone tree: off the zones too.
            despawn_all(&mut commands, &existing);
            let scatter_clear = |p: SVec2| open(p) && !inside(&zone_bins, &zones, 0, p) && (w.vegetation.is_empty() || w.tree_loss(p).is_none());
            // [r43-land] The flat map's ground tufts only: a landscape's low
            // plants stand on it as plants (`undergrowth`).
            let mut geo = if w.landscape.is_flat() { scatter_nature(&cfg, &assets.palette, w.config.seed, &scatter_clear) } else { Geometry::default() };
            nd_procgen::climate::snow_cover(&mut geo, assets.palette.snow);
            spawn_geometry(&mut commands, &mut meshes, &mats, &geo, ScatterTag);
        }
        if replace {
            // Felled ground stays open (burnt trees stand as snags).
            let clear = |p: SVec2| open(p) && w.tree_loss(p) != Some(nd_sim::vegetation::TreeLoss::Felled);
            forest.placed.clear();
            if !w.landscape.is_flat() {
                // Every tile of the land has a floor, trees or none.
                let half = SVec2::splat(w.landscape.land_half() - 1.0);
                let (lo, hi) = (forest_tile_of(-half), forest_tile_of(half));
                forest.placed.extend((lo.0..=hi.0).flat_map(|i| (lo.1..=hi.1).map(move |j| ((i, j), Vec::new()))));
            }
            for s in place_forest(w, &assets.palette, &cfg, &clear) {
                forest.placed.entry(forest_tile_of(s.p)).or_default().push(s);
            }
            forest.place_sig = Some(place_sig);
        }
    }
    // [r19-wild] The forests, groves and lone trees over the same open
    // land, off the lots that do not hold their wild trees (a built lot
    // draws the trees it kept itself): only the tiles under lots that
    // changed are filtered again (all of them after a new placement).
    let mut dirty: Option<HashSet<(i32, i32)>> = if replace { None } else { Some(HashSet::new()) };
    if let Some(d) = dirty.as_mut() {
        lose_placed(&mut forest.placed, &newly_lost, d);
        if let Some(ground) = nd_procgen::drawn_ground::current(w).filter(|_| !regraded.is_empty()) {
            reseat(&mut forest.placed, &regraded, &|p| ground.height(w, p), d);
        }
    }
    if replace || forest.lots_key != Some(lots_key) {
        let _tl = crate::frame_stats::span("forest_lots");
        let now: HashMap<nd_sim::LotId, (SVec2, SVec2, u64)> = w
            .wild_free_lots()
            .map(|(id, l)| {
                // The outline's box, centre and corner count stand for it
                // (a recut moves them).
                let (lo, hi) = poly_box(&l.polygon);
                let sig = nd_sim::hash::mix2(nd_sim::hash::mix2((l.center.x.to_bits() as u64) << 32 | l.center.y.to_bits() as u64, l.polygon.len() as u64), (lo.x.to_bits() as u64) << 32 | hi.y.to_bits() as u64);
                (id, (lo, hi, sig))
            })
            .collect();
        if let Some(d) = dirty.as_mut() {
            for (id, (lo, hi, h)) in &now {
                if forest.free.get(id).map(|o| o.2) != Some(*h) {
                    tiles_over(*lo, *hi, d);
                }
            }
            for (id, (lo, hi, h)) in &forest.free {
                if now.get(id).map(|o| o.2) != Some(*h) {
                    tiles_over(*lo, *hi, d);
                }
            }
        }
        forest.free = now;
        forest.lots_key = Some(lots_key);
    }
    let todo: Vec<(i32, i32)> = match &dirty {
        None => {
            forest.shown.clear();
            forest.placed.keys().copied().collect()
        }
        Some(d) => d.iter().copied().collect(),
    };
    if !todo.is_empty() {
        // The lots that reach the tiles to filter, binned.
        let (mut lo, mut hi) = (SVec2::splat(f32::MAX), SVec2::splat(f32::MIN));
        for k in &todo {
            lo = lo.min(SVec2::new(k.0 as f32, k.1 as f32) * FOREST_TILE);
            hi = hi.max(SVec2::new(k.0 as f32 + 1.0, k.1 as f32 + 1.0) * FOREST_TILE);
        }
        let lots: Vec<(SVec2, SVec2, &[SVec2])> = forest
            .free
            .iter()
            .filter(|(_, (a, b, _))| a.x <= hi.x && a.y <= hi.y && b.x >= lo.x && b.y >= lo.y)
            .filter_map(|(id, (a, b, _))| w.lots.get(*id).map(|l| (*a, *b, l.polygon.as_slice())))
            .collect();
        let off = OffLots::new(&lots, cfg.half_size);
        for k in &todo {
            // [r43-land] A tile with no trees is kept too: low plants grow
            // on its floor (`undergrowth`).
            let keep: Option<Vec<nd_procgen::terrain::forest::TreeSpot>> = forest.placed.get(k).map(|v| v.iter().filter(|s| !off.on_one(s.p)).copied().collect());
            match keep {
                Some(keep) => forest.shown.insert(*k, keep),
                None => forest.shown.remove(k),
            };
        }
    }
    if dirty.as_ref().is_some_and(|d| d.is_empty()) {
        return;
    }
    stats.forest = spawn_forest(&mut commands, &mut meshes, &mats, &mut models, &assets.palette, &forest.shown, dirty.as_ref(), &tiles, redo_all);
}

/// [r34-trees] (fix pass) The lots the forest keeps off, binned: is a
/// plant on one of them.
struct OffLots<'a> {
    lots: &'a [(SVec2, SVec2, &'a [SVec2])],
    bins: ZoneBins,
}

impl<'a> OffLots<'a> {
    fn new(lots: &'a [(SVec2, SVec2, &'a [SVec2])], half_size: f32) -> Self {
        OffLots { lots, bins: ZoneBins::new(lots, half_size, 0.0) }
    }

    fn on_one(&self, p: SVec2) -> bool {
        self.bins.at(p).iter().any(|&i| {
            let (lo, hi, poly) = &self.lots[i as usize];
            p.x >= lo.x && p.x <= hi.x && p.y >= lo.y && p.y <= hi.y && nd_sim::zoning::point_in_polygon(p, poly)
        })
    }
}

/// [r34-trees] (fix pass 2) The land the wild density reads (height over
/// the site's low ground, signed water distance): the landscape's; on a
/// flat map level ground with no water, as the sim reads it
/// (`World::wild_site`), so a lot's wild density in the sim (which lots
/// hold their forest) and the trees placed agree. (The flat map's drawn
/// hills only lift the trees: `draw_y`.)
pub(super) fn wild_ground(w: &World) -> impl Fn(SVec2) -> (f32, f32) + '_ {
    let flat = w.landscape.is_flat();
    // [r25-site] Heights from the site's low ground: what grows "up high"
    // is high above the valley floor, not above the sea.
    let base = w.landscape.base_level();
    move |p: SVec2| if flat { (0.0, 1e4) } else { (w.landscape.height(p) - base, w.landscape.water_distance(p)) }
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
    let flat = w.landscape.is_flat();
    let hills = nd_procgen::flat_height(cfg);
    let ground = wild_ground(w);
    // Each plant stands at its own ground height (not lifted vertex by
    // vertex afterwards like the scatter: the tiles' bounds must be right
    // for culling and the distance bands, and a trunk stays upright).
    // [r43-land] The ground as drawn: the gullies are cut into the mesh.
    let drawn = nd_procgen::drawn_ground::current(w);
    let draw_y = |p: SVec2| if flat { hills(p) } else { drawn.as_ref().map_or_else(|| w.ground_height(p), |d| d.height(w, p)) };
    // Burnt ground (`World::tree_loss`): its trees stand as charred snags,
    // a little lower; its bushes are gone (as `lose_placed` does).
    let burnt = |p: SVec2| w.tree_loss(p) == Some(nd_sim::vegetation::TreeLoss::Burnt);
    let inp = ForestInput { half: cfg.half_size - 20.0, ground: &ground, draw_y: &draw_y, clear, burnt: &burnt };
    forest_spots(&field, w.config.seed, &inp)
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
    /// [r42-look] A tile's floor (`undergrowth::Floor`: the litter and the
    /// undergrowth hang on it).
    Floor,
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
/// shadows.) Per frame this is a distance per tile entity (~0.01 ms).
/// [r36-trees] (fix pass) A near tile's trees exist only while it is shown:
/// they are spawned as instances when it comes near and despawned when it
/// goes ([`NearTrees`]; review r36-trees #4: every tree on the map was 3-4
/// entities, in hidden tiles too, which the visibility, transform and
/// extraction systems walked every frame). The drawn count is what the
/// camera saw: far meshes and tree instances (a near tile has no mesh).
#[allow(clippy::too_many_arguments)]
pub(super) fn forest_lod(
    mut commands: Commands,
    sim: Res<Sim>,
    camera: Query<&GlobalTransform, With<crate::camera::OrbitCamera>>,
    lighting: Res<Lighting>,
    fm: Option<Res<super::foliage::FoliageMats>>,
    mats: Res<Materials>,
    mut tiles: Query<(Entity, &ForestTile, &mut Visibility, &ViewVisibility, Option<&NearTrees>)>,
    trees: Query<(&ForestTree, &ViewVisibility)>,
    mut stats: ResMut<RenderStats>,
) {
    let _t = crate::frame_stats::span("forest_lod");
    let Some(mut cam) = camera.iter().next().map(|t| t.translation()) else { return };
    // [r36-trees] The camera's height over the ground under it, as the
    // rocks' (`rocks_lod`): over sea level every tile of a high site
    // (Joshua Tree at ~1,200 m) counted as far.
    cam.y -= sim.world.ground_height(SVec2::new(cam.x, cam.z));
    let detail = lighting.nature;
    let near_r = if detail == NatureDetail::Low { FOREST_NEAR_LOW } else { FOREST_NEAR };
    let group_size = FOREST_TILE * FOREST_GROUP as f32;
    // A group splits while any tile of it may show its full trees.
    let split = |g: (i32, i32)| forest_dist(cam, SVec2::new(g.0 as f32, g.1 as f32) * group_size, group_size) < near_r + FOREST_FADE;
    let (mut items, mut tris) = (0, 0);
    for (e, t, mut vis, seen, near_trees) in tiles.iter_mut() {
        if seen.get() {
            items += 1;
            tris += t.tris as usize;
        }
        let show = detail != NatureDetail::Off
            && match t.part {
                ForestPart::Group => !split(t.key),
                ForestPart::Floor => forest_dist(cam, SVec2::new(t.key.0 as f32, t.key.1 as f32) * FOREST_TILE, FOREST_TILE) < super::undergrowth::LITTER_REACH,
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
        let want = if show { Visibility::Inherited } else { Visibility::Hidden };
        if *vis != want {
            if let (Some(trees), Some(fm)) = (near_trees, fm.as_deref()) {
                if show {
                    trees.spawn(&mut commands, e, fm, &mats);
                } else {
                    commands.entity(e).despawn_related::<Children>();
                }
            }
            *vis = want;
        }
    }
    for (t, seen) in &trees {
        if seen.get() {
            items += 1;
            tris += t.0 as usize;
        }
    }
    stats.nature_drawn[0] = items;
    stats.nature_drawn[1] = tris;
}

/// [r36-trees] (fix pass) A near forest tile's trees, each an instance of
/// one of the species' models (`terrain::forest::instance`): spawned as
/// the tile's children while it is shown ([`forest_lod`]).
#[derive(Component)]
pub(super) struct NearTrees(Vec<TreeInst>);

/// One tree of a near tile: its model, where it stands (turned and
/// scaled), its leaf tint (`foliage::tint_tag`).
struct TreeInst {
    m: ModelMeshes,
    tf: Transform,
    tint: u32,
}

/// [r36-trees] (fix pass) A forest tree's instance mesh and its triangles
/// (for `status.render.forest.drawn`).
#[derive(Component)]
pub(super) struct ForestTree(u32);

impl NearTrees {
    /// The trees as the tile's children: per tree its base (leaf cards and
    /// cores, drawn while the tile is near), its detail cards (within the
    /// crossfade, `foliage::FADE_AT`, dissolving into the base as they go)
    /// and its bark; every model is drawn once on the GPU for all its
    /// instances.
    fn spawn(&self, commands: &mut Commands, tile: Entity, fm: &super::foliage::FoliageMats, mats: &Materials) {
        use super::foliage::Lod;
        let reach = super::foliage::FADE_AT + super::foliage::FADE_HALF + 40.0;
        let mut batch = Vec::with_capacity(self.0.len() * 3);
        let mut extra = Vec::new();
        for t in &self.0 {
            let tag = || bevy::mesh::MeshTag(t.tint);
            if let Some((h, n)) = &t.m.leaves {
                batch.push((Mesh3d(h.clone()), MeshMaterial3d(fm.leaves[Lod::Whole as usize].clone()), t.tf, tag(), ForestTree(*n), ChildOf(tile)));
            }
            if let Some((h, n)) = &t.m.bark {
                // (Tag 0: bark is not tinted.)
                batch.push((Mesh3d(h.clone()), MeshMaterial3d(fm.bark[Lod::Whole as usize].clone()), t.tf, bevy::mesh::MeshTag(0), ForestTree(*n), ChildOf(tile)));
            }
            if let Some((h, n)) = &t.m.detail {
                // [r36-trees] (fix 2) No shadows from the detail cards: the
                // base cards and cores cast the crown's (leafy) shadow, and
                // every detail card was drawn again into each shadow cascade
                // (the render thread's draws and the GPU's shadow passes).
                extra.push((Mesh3d(h.clone()), MeshMaterial3d(fm.leaves[Lod::Near as usize].clone()), t.tf, tag(), ForestTree(*n), VisibilityRange { start_margin: 0.0..0.0, end_margin: reach..reach, use_aabb: false }, NotShadowCaster, ChildOf(tile)));
            }
            // (A cactus's or a dead bush's solid parts.)
            if let Some((h, n)) = &t.m.core {
                commands.spawn((Mesh3d(h.clone()), MeshMaterial3d(mats.surface(Surface::Foliage)), t.tf, ForestTree(*n), ChildOf(tile)));
            }
        }
        commands.spawn_batch(batch);
        commands.spawn_batch(extra);
    }
}

/// [r36-trees] The instanced forest's models (`terrain::forest::draw_model`):
/// each model's meshes, made the first time a plant needs them, again
/// when the palette changes.
#[derive(Default)]
pub(super) struct ForestModels {
    palette: u64,
    models: HashMap<nd_procgen::terrain::forest::ModelKey, ModelMeshes>,
}

/// A model's meshes and their triangles: the base leaf cards and the crowns'
/// cores (always drawn near), the detail cards (within the crossfade,
/// `foliage::FADE_AT`), the bark, and whatever else stays solid.
#[derive(Clone, Default)]
struct ModelMeshes {
    leaves: Option<(Handle<Mesh>, u32)>,
    detail: Option<(Handle<Mesh>, u32)>,
    bark: Option<(Handle<Mesh>, u32)>,
    core: Option<(Handle<Mesh>, u32)>,
}

impl ForestModels {
    /// Forget the models when the palette changed (once per rebuild; review
    /// r36-trees #6: it was hashed per tree).
    fn sync_palette(&mut self, palette: &nd_procgen::palette::Palette) {
        let ph = {
            let mut h = DefaultHasher::new();
            format!("{:?}{:?}{:?}{:?}", palette.foliage, palette.bark, palette.snow, palette.foliage_dry).hash(&mut h);
            h.finish()
        };
        if ph != self.palette {
            self.palette = ph;
            self.models.clear();
        }
    }

    fn get(&mut self, meshes: &mut Assets<Mesh>, palette: &nd_procgen::palette::Palette, key: nd_procgen::terrain::forest::ModelKey) -> ModelMeshes {
        self.models
            .entry(key)
            .or_insert_with(|| {
                let g = nd_procgen::terrain::forest::draw_model(palette, key);
                let mut detail = MeshData::default();
                let (mut bark, mut core) = (g.get(Surface::Bark).clone(), g.get(Surface::Foliage).clone());
                let mut base = g.get(Surface::Leaves).clone();
                for lod in nd_procgen::Lod::DETAIL {
                    for (s, m) in g.detail_iter(lod) {
                        match s {
                            // (Mid, the crown's shell, is drawn as far as the
                            // tile is near: past the crossfade a crown is all
                            // of its base and Mid.)
                            Surface::Leaves if lod == nd_procgen::Lod::Mid => base.append(m),
                            Surface::Leaves => detail.append(m),
                            Surface::Bark => bark.append(m),
                            Surface::Foliage => core.append(m),
                            _ => {}
                        }
                    }
                }
                let mut add = |m: &MeshData| (!m.is_empty()).then(|| (meshes.add(to_mesh(m, true)), (m.indices.len() / 3) as u32));
                ModelMeshes { leaves: add(&base), detail: add(&detail), bark: add(&bark), core: add(&core) }
            })
            .clone()
    }
}

/// [r19-wild] Spawn the placed plants by tile, near and far; tiles whose
/// plants are unchanged are kept. [r34-trees] (fix pass) With `dirty`, only
/// those tiles (and their groups) are looked at; the rest stand as they
/// are. Returns (plants, near triangles, far triangles, tiles).
#[allow(clippy::too_many_arguments)]
fn spawn_forest(
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    mats: &Materials,
    models: &mut ForestModels,
    palette: &nd_procgen::palette::Palette,
    tiles: &HashMap<(i32, i32), Vec<nd_procgen::terrain::forest::TreeSpot>>,
    dirty: Option<&HashSet<(i32, i32)>>,
    existing: &Query<(Entity, &ForestTile)>,
    redo_all: bool,
) -> [usize; 4] {
    use nd_procgen::terrain::forest::{draw_tree_far, TreeSpot};
    let _t = crate::frame_stats::span("sync_forest");
    models.sync_palette(palette);
    let _tm = crate::frame_stats::span("forest_tiles");
    let tile_hash = |v: &[TreeSpot]| {
        let mut h = DefaultHasher::new();
        for s in v {
            (s.p.x.to_bits(), s.p.y.to_bits(), s.y.to_bits(), s.h.to_bits(), s.burnt).hash(&mut h);
        }
        h.finish()
    };
    // The tiles and groups looked at: all, or the dirty ones'.
    let look: Vec<(i32, i32)> = match dirty {
        None => tiles.keys().copied().collect(),
        Some(d) => d.iter().copied().filter(|k| tiles.contains_key(k)).collect(),
    };
    let groups: HashSet<(i32, i32)> = match dirty {
        None => tiles.keys().map(|k| forest_group(*k)).collect(),
        Some(d) => d.iter().map(|k| forest_group(*k)).collect(),
    };
    let hashes: HashMap<(i32, i32), u64> = look.iter().map(|k| (*k, tile_hash(&tiles[k]))).collect();
    // The groups' hashes: their tiles' in order.
    let mut group_tiles: HashMap<(i32, i32), Vec<(i32, i32)>> = HashMap::new();
    for k in tiles.keys() {
        let g = forest_group(*k);
        if groups.contains(&g) {
            group_tiles.entry(g).or_default().push(*k);
        }
    }
    let group_hashes: HashMap<(i32, i32), u64> = group_tiles
        .iter_mut()
        .map(|(g, ks)| {
            ks.sort_unstable();
            let mut h = DefaultHasher::new();
            for k in ks.iter() {
                (k, hashes.get(k).copied().unwrap_or_else(|| tile_hash(&tiles[k]))).hash(&mut h);
            }
            (*g, h.finish())
        })
        .collect();
    // Keep the tiles and groups that are unchanged (or not looked at);
    // drop the rest.
    let (mut kept, mut kept_groups): (HashSet<(i32, i32)>, HashSet<(i32, i32)>) = (HashSet::new(), HashSet::new());
    for (e, t) in existing.iter() {
        let group = t.part == ForestPart::Group;
        let looked = if group { groups.contains(&t.key) } else { dirty.is_none_or(|d| d.contains(&t.key)) };
        let (now, set) = if group { (group_hashes.get(&t.key), &mut kept_groups) } else { (hashes.get(&t.key), &mut kept) };
        if !redo_all && (!looked || now == Some(&t.hash)) {
            set.insert(t.key);
        } else {
            commands.entity(e).despawn();
        }
    }
    let mut todo: Vec<(i32, i32)> = look.iter().copied().filter(|k| !kept.contains(k)).collect();
    todo.sort_unstable();
    let mut todo_groups: Vec<(i32, i32)> = group_tiles.keys().copied().filter(|g| !kept_groups.contains(g)).collect();
    todo_groups.sort_unstable();
    // Build the tiles' meshes (and the changed groups' far meshes) on a few threads.
    // [r38-load] The meshes too (their tangents were made one after another
    // on the frame).
    let far_meshes = |spots: &mut dyn Iterator<Item = &TreeSpot>| -> Vec<(Surface, Mesh, u32)> {
        let (far, far_c) = draw_plants(spots, palette.snow, |g, s| draw_tree_far(g, palette, s));
        geometry_layers(&far).map(|(lod, s, data)| (s, forest_mesh(data, s == Surface::Leaves, far_c.get(&(lod, s))), (data.indices.len() / 3) as u32)).collect()
    };
    // [r36-trees] The near trees are instances (below); a tile's far
    // silhouettes are merged here.
    let built = super::mesh_util::par_map(&todo, 4, |k| far_meshes(&mut tiles[k].iter()));
    let built_groups = super::mesh_util::par_map(&todo_groups, 4, |g| far_meshes(&mut group_tiles[g].iter().flat_map(|k| tiles[k].iter())));
    for (key, far) in todo.iter().zip(built) {
        // [r36-trees] The near trees: each an instance of one of the
        // species' models, spawned by `forest_lod` while the tile is near.
        let trees: Vec<TreeInst> = tiles[key]
            .iter()
            .map(|s| {
                let inst = nd_procgen::terrain::forest::instance(palette, s);
                let tf = Transform { translation: Vec3::new(inst.at.x, inst.at.y, inst.at.z), rotation: Quat::from_rotation_y(inst.turn), scale: Vec3::new(inst.scale.x, inst.scale.y, inst.scale.z) };
                TreeInst { m: models.get(meshes, palette, inst.key), tf, tint: super::foliage::tint_tag(inst.leaf) }
            })
            .collect();
        commands.spawn((Transform::IDENTITY, Visibility::Hidden, ForestTile { key: *key, hash: hashes[key], part: ForestPart::Near, tris: 0 }, NearTrees(trees)));
        // [r42-look] What is under them (laid when the camera comes near).
        let around = (-1..=1).flat_map(|i| (-1..=1).map(move |j| (key.0 + i, key.1 + j))).filter(|k| k != key);
        let floor = super::undergrowth::Floor::new(SVec2::new(key.0 as f32, key.1 as f32) * FOREST_TILE, FOREST_TILE, &tiles[key], around.filter_map(|k| tiles.get(&k)).flatten());
        commands.spawn((Transform::IDENTITY, Visibility::Inherited, ForestTile { key: *key, hash: hashes[key], part: ForestPart::Floor, tris: 0 }, floor));
        for (s, mesh, tris) in far {
            let tag = ForestTile { key: *key, hash: hashes[key], part: ForestPart::Far, tris };
            commands.spawn((Mesh3d(meshes.add(mesh)), MeshMaterial3d(mats.surface(s)), Transform::IDENTITY, tag, Visibility::Hidden, NotShadowCaster));
        }
    }
    for (g, far) in todo_groups.iter().zip(built_groups) {
        for (s, mesh, tris) in far {
            let tag = ForestTile { key: *g, hash: group_hashes[g], part: ForestPart::Group, tris };
            commands.spawn((Mesh3d(meshes.add(mesh)), MeshMaterial3d(mats.surface(s)), Transform::IDENTITY, tag, Visibility::Inherited, NotShadowCaster));
        }
    }
    // Triangles: an estimate from the plants (the kept tiles are not rebuilt).
    let (mut near_tris, mut far_tris) = (0, 0);
    let mut plants = 0;
    for s in tiles.values().flatten() {
        let (n, f) = nd_procgen::terrain::forest::triangles_of(s.species);
        near_tris += n;
        far_tris += f;
        plants += 1;
    }
    [plants, near_tris, far_tris, tiles.len()]
}

#[cfg(test)]
mod forest_lod_tests {
    use super::*;

    /// [r34-trees] (fix pass, review r34 #1) The open land's forest keeps
    /// off a neighbour's back plot (a car park, a granny flat: drawn with
    /// roofs and tarmac though nothing is built on the lot itself) and off
    /// a built lot, and stands on a wooded lot nothing was ever built on.
    #[test]
    fn the_forest_keeps_off_back_plots_and_built_lots() {
        use nd_sim::estate::{BackLot, BackUse};
        use nd_sim::vegetation::{WildField, WOODED_DENSITY};
        // A map with a closed forest (0.62 and up) along a 180 m stretch
        // near its middle.
        let site = nd_sim::vegetation::Site { height: 0.0, water: 1e4, slope: 0.0, relief: 0.0 };
        let (mut w, best) = (1..60u64)
            .find_map(|seed| {
                let w = World::new(nd_sim::WorldConfig { seed, emergencies: false, society: false, landscape: nd_sim::landscape::LandscapeParams { climate: nd_sim::landscape::Climate::Temperate, ..nd_sim::landscape::LandscapeParams::flat() }, ..Default::default() });
                let field = WildField::of(&w);
                let mut best = (f32::MIN, SVec2::ZERO);
                for i in -16..=16 {
                    for j in -16..=16 {
                        let c = SVec2::new(i as f32, j as f32) * 40.0;
                        let d = (-3..=3).map(|k| field.density_wild(c + SVec2::new(k as f32 * 30.0, 30.0), &site)).fold(f32::MAX, f32::min);
                        if d > best.0 {
                            best = (d, c);
                        }
                    }
                }
                (best.0 >= 0.62).then_some((w, best))
            })
            .expect("a map with a forest to build in");
        w.economy.treasury = 5_000_000.0;
        let c = best.1;
        w.add_road(&[c - SVec2::new(110.0, 0.0), c + SVec2::new(110.0, 0.0)], 1, 1);
        w.add_zone(vec![c + SVec2::new(-100.0, 8.0), c + SVec2::new(100.0, 8.0), c + SVec2::new(100.0, 50.0), c + SVec2::new(-100.0, 50.0)], nd_sim::LandUse::Residential);
        let mut ids: Vec<nd_sim::LotId> = w.lots.iter().filter(|(_, l)| l.building.is_none()).map(|(id, _)| id).filter(|id| w.lot_wild_density(*id) >= WOODED_DENSITY).collect();
        ids.sort_by(|a, b| w.lots[*a].center.x.total_cmp(&w.lots[*b].center.x));
        assert!(ids.len() >= 4, "wooded lots: {}", ids.len());
        let (house, park, flat, wild) = (ids[0], ids[1], ids[2], ids[3]);
        w.build_on(house);
        let by = w.lots[house].building.expect("built");
        for (lot, use_) in [(park, BackUse::CarPark), (flat, BackUse::Adu)] {
            w.lots[lot].landlocked = true;
            w.estate.backlots.insert(lot, BackLot { by, use_, since_day: 0, jobs: 0, homes: 0, beds: 0, spaces: 0, floors: 1, paid: 0.0, from_city: false });
            assert!(w.back_lot_use(lot).is_some(), "{use_:?} in use");
        }
        assert!(w.lot_holds_wild(wild) && !w.lot_holds_wild(park) && !w.lot_holds_wild(flat) && !w.lot_holds_wild(house));
        let cfg = terrain_config(&w);
        let pal = nd_procgen::climate::palette_for(&nd_procgen::Palette::default(), nd_sim::landscape::Climate::Temperate);
        let placed = place_forest(&w, &pal, &cfg, &|_| true);
        let polys: Vec<(nd_sim::LotId, Vec<SVec2>)> = w.wild_free_lots().map(|(id, l)| (id, l.polygon.clone())).collect();
        let lots: Vec<(SVec2, SVec2, &[SVec2])> = polys.iter().map(|(_, p)| { let (lo, hi) = poly_box(p); (lo, hi, p.as_slice()) }).collect();
        let off = OffLots::new(&lots, cfg.half_size);
        let shown: Vec<_> = placed.iter().filter(|s| !off.on_one(s.p)).collect();
        let on = |id: nd_sim::LotId, v: &mut dyn Iterator<Item = SVec2>| v.filter(|p| w.lots[id].contains(*p)).count();
        for (id, what) in [(park, "car park"), (flat, "granny flat"), (house, "house")] {
            assert!(on(id, &mut placed.iter().map(|s| s.p)) > 0, "the forest grew on the {what}'s lot before");
            assert_eq!(on(id, &mut shown.iter().map(|s| s.p)), 0, "a wild tree through the {what}");
        }
        assert!(on(wild, &mut shown.iter().map(|s| s.p)) > 0, "the wooded lot nothing was built on keeps its trees");
    }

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

#[cfg(test)]
mod lost_trees_tests {
    use super::*;
    use nd_procgen::terrain::forest::{forest_spots, ForestField, ForestInput, Species, TreeSpot};
    use nd_sim::vegetation::{loss_cell, TreeLoss};

    fn place(burnt: &dyn Fn(SVec2) -> bool, clear: &dyn Fn(SVec2) -> bool) -> Vec<TreeSpot> {
        let field = ForestField::new(11, nd_procgen::climate::Flora::default());
        let ground = |_: SVec2| (0.0, 1e4);
        // Half 600 m: under the map's cap on plants, so the cap never picks.
        let inp = ForestInput { half: 600.0, ground: &ground, draw_y: &|_| 0.0, clear, burnt };
        forest_spots(&field, 11, &inp)
    }

    fn key(v: &[TreeSpot]) -> Vec<(u32, u32, u32, bool)> {
        let mut k: Vec<_> = v.iter().map(|s| (s.p.x.to_bits(), s.p.y.to_bits(), s.h.to_bits(), s.burnt)).collect();
        k.sort_unstable();
        k
    }

    /// [r35-burn] A fire's newly burnt cells applied to the placed forest
    /// tile by tile give the forest a whole new placement would: snags
    /// where trees stood on the burnt cells, no bushes there, nothing on
    /// felled cells, the rest untouched; only the tiles touched are dirty.
    #[test]
    fn burnt_cells_patched_into_the_forest_match_a_new_placement() {
        let before = place(&|_| false, &|_| true);
        let mut cells: HashMap<(i32, i32), TreeLoss> = HashMap::new();
        for i in -8..4 {
            for j in -3..6 {
                cells.insert((i, j), if i < -6 { TreeLoss::Felled } else { TreeLoss::Burnt });
            }
        }
        let loss = |p: SVec2| cells.get(&loss_cell(p)).copied();
        let after = place(&|p| loss(p) == Some(TreeLoss::Burnt), &|p| loss(p) != Some(TreeLoss::Felled));
        let mut placed: HashMap<(i32, i32), Vec<TreeSpot>> = HashMap::new();
        for s in &before {
            placed.entry(forest_tile_of(s.p)).or_default().push(*s);
        }
        let mut list: Vec<_> = cells.iter().map(|(c, k)| (*c, *k)).collect();
        list.sort_unstable_by_key(|x| x.0);
        let mut dirty = HashSet::new();
        lose_placed(&mut placed, &list, &mut dirty);
        let patched: Vec<TreeSpot> = placed.values().flatten().copied().collect();
        assert_eq!(key(&patched), key(&after), "the patch is the placement");
        let snags = after.iter().filter(|s| s.burnt && s.species == Species::Dead && loss(s.p) == Some(TreeLoss::Burnt)).count();
        assert!(snags >= 5, "snags stand on the burnt ground: {snags}");
        assert!(!after.iter().any(|s| loss(s.p).is_some() && s.species == Species::Bush), "no bushes on lost ground");
        assert!(!after.iter().any(|s| loss(s.p) == Some(TreeLoss::Felled)), "nothing on felled ground");
        assert!(!dirty.is_empty() && dirty.len() <= 4, "only the tiles under the cells: {}", dirty.len());
    }

    /// [r43-land] Ground drawn anew takes the trees on it along (a gully
    /// filled under a new pylon left them standing in its old bed), and only
    /// them.
    #[test]
    fn trees_go_with_the_ground_drawn_again() {
        let mut placed: HashMap<(i32, i32), Vec<TreeSpot>> = HashMap::new();
        for s in place(&|_| false, &|_| true) {
            placed.entry(forest_tile_of(s.p)).or_default().push(s);
        }
        let (lo, hi) = (SVec2::new(-300.0, 100.0), SVec2::new(-100.0, 228.0));
        let inside = |p: SVec2| p.x >= lo.x && p.y >= lo.y && p.x <= hi.x && p.y <= hi.y;
        let mut dirty = HashSet::new();
        reseat(&mut placed, &[(lo, hi)], &|_| 0.0, &mut dirty);
        assert!(dirty.is_empty(), "nothing moved: no tile is drawn again");
        reseat(&mut placed, &[(lo, hi)], &|p| if p.x < -200.0 { -4.0 } else { 0.0 }, &mut dirty);
        let sunk = placed.values().flatten().filter(|s| s.y == -4.0).count();
        assert!(sunk > 3 && placed.values().flatten().all(|s| s.y == if inside(s.p) && s.p.x < -200.0 { -4.0 } else { 0.0 }), "{sunk} trees went down");
        assert!(dirty.iter().all(|k| placed[k].iter().any(|s| s.y == -4.0)) && !dirty.is_empty());
    }
}
