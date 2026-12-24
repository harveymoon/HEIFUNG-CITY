//! The landscape's ground, water and works, and the ships on the water.
//!
//! [refactor/app] Split out of `render.rs`.

use super::ground_ahead::{build_update, build_works, GroundUpdate, Shown, WorkPieces};
use super::*;
use nd_procgen::lot_ground::TerrainProbe;
use std::sync::Arc;

#[derive(Component)]
pub(super) struct WaterTag;
#[derive(Component, Clone)]
pub(super) struct WaterworksTag;
#[derive(Component)]
pub(super) struct ShipTag;

#[derive(Resource, Default)]
pub(super) struct LandscapeRender {
    /// What the ground and works were built for.
    pub(super) signature: Option<u64>,
    /// What the water sheet was built for: the map alone, so a road edit
    /// leaves it be.
    pub(super) water_signature: Option<u64>,
    /// [refactor/procgen] The ground in tiles, each its own entity (culled
    /// on its own): an edit rebuilds only the tiles it moved.
    pub(super) tiles: Option<Arc<nd_procgen::terrain::LandscapeTiles>>,
    pub(super) tile_ents: Vec<Option<Entity>>,
    /// [r43-surf] Counts the ground's redraws, for `coast_look`.
    pub(super) coast_version: u64,
    /// [r44-ground] Counts the times the coast itself moved (or came anew).
    pub(super) coast_moved: u64,
    /// [r44-ground] What is built in, over and against the ground, as drawn:
    /// each piece's fingerprint and its entities.
    works: HashMap<u64, Vec<Entity>>,
    /// [r44-ground] The next batch's ground, made before it is shown.
    pub(super) ahead: super::ground_ahead::Ahead,
    /// And the shore's props that go with the ground just redrawn, for
    /// `sync_shore_props`.
    pub(super) shore_ready: Option<super::coast_look::ShoreLaid>,
    /// [r38-load] A new city's ground, built on a worker thread
    /// (`first_build`), to be spawned.
    pub(super) ready: Option<GroundReady>,
    /// [r38-load] And its far land, for `far::sync_far`.
    pub(super) far_ready: Option<super::far::FarBuilt>,
    /// [refactor/app] The counters `signature` was hashed under.
    pub(super) gate: Gate<((u64, u64, u64, u64, usize, u64, bool, u64, u64, u64), (u64, usize, u64))>,
    /// [r43-land] The cleared ground's key (`World::cleared_ground_key`,
    /// which visits every lot) and the stamp it was read at.
    cleared: (u64, u64),
    /// [r43-land] The squares of ground drawn again since the forest last
    /// looked: its trees there are set on the ground anew.
    pub(super) regraded: Vec<(SVec2, SVec2)>,
    /// [economy] One mesh per `ShipKind` (freighter, ferry, trawler, yacht, sailboat).
    pub(super) ship_meshes: Option<[Handle<Mesh>; 6]>,
    /// Each drawn ship and the kind its mesh shows.
    pub(super) ships: HashMap<nd_sim::ports::ShipId, (Entity, nd_sim::ports::ShipKind)>,
    /// [berthing] Each shipping port's crane gear (trolley, hoist rope,
    /// spreader, the box on it), drawn while a freighter is worked.
    pub(super) cranes: HashMap<nd_sim::ports::PortId, [Entity; 4]>,
    pub(super) crane_meshes: Option<[Handle<Mesh>; 4]>,
}

impl LandscapeRender {
    /// The cleared ground's key: read again only when what it depends on
    /// changed (`cleared_ground_stamp`, a few counters).
    pub(super) fn cleared_key(&mut self, w: &World) -> u64 {
        let stamp = w.cleared_ground_stamp();
        if self.cleared.0 != stamp || self.cleared.1 == 0 {
            self.cleared = (stamp, w.cleared_ground_key() | 1);
        }
        self.cleared.1
    }

    /// [r44-ground] The ground on screen, for an update to be made against
    /// (`shore`: its props as they lie). None: none is drawn.
    pub(super) fn shown(&self, shore: Option<HashMap<(i32, i32), u64>>) -> Option<Shown> {
        Some(Shown { tiles: self.tiles.clone()?, works: self.works.keys().copied().collect(), shore })
    }

    /// Put the pieces of `made` that are new on screen, take away those gone.
    fn show_works(&mut self, commands: &mut Commands, meshes: &mut Assets<Mesh>, mats: &Materials, made: WorkPieces) {
        let mut old = std::mem::take(&mut self.works);
        for (k, piece) in made {
            let ents = match piece {
                Some(ready) => super::cell_jobs::spawn_meshes(commands, meshes, mats, ready, WaterworksTag),
                None => old.remove(&k).unwrap_or_default(),
            };
            self.works.entry(k).or_default().extend(ents);
        }
        for e in old.into_values().flatten() {
            commands.entity(e).despawn();
        }
    }
}

/// [berthing] The boom the trolley runs under, the spreader's lowest over
/// the ship's deck stacks and over the quay (m).
const CRANE_TROLLEY_Y: f32 = 30.2;
const CRANE_LOW_SHIP: f32 = 9.5;
const CRANE_LOW_QUAY: f32 = 4.6;

#[derive(Component)]
pub(super) struct CraneGear;

fn crane_meshes(meshes: &mut Assets<Mesh>) -> [Handle<Mesh>; 4] {
    let mut unit = |c: [f32; 4], size: Vec3, at: Vec3| {
        let mut m = MeshData::default();
        m.boxed(at, size, 0.0, c);
        meshes.add(shared_mesh(&m, true))
    };
    let yellow = [0.95, 0.72, 0.1, 1.0];
    [
        // Trolley (x along the boom), a rope 1 m long hanging from y = 0
        // (scaled to the drop), the spreader frame, and a 40 ft box below it.
        unit([0.25, 0.26, 0.28, 1.0], Vec3::new(3.0, 1.2, 2.6), Vec3::ZERO),
        unit([0.1, 0.1, 0.1, 1.0], Vec3::new(0.12, 1.0, 0.12), Vec3::new(0.0, -0.5, 0.0)),
        unit(yellow, Vec3::new(2.6, 0.35, 12.4), Vec3::ZERO),
        unit([1.0, 1.0, 1.0, 1.0], Vec3::new(2.44, 2.6, 12.2), Vec3::new(0.0, -1.5, 0.0)),
    ]
}

/// [berthing] Colours of the boxes the crane swings, by move.
const BOX_PAINTS: usize = 6;

/// [fix/review-app] Bring `drawn` (sim id to entity, and what it was drawn
/// as) in line with the `live` sim collection. Returns the entities to
/// despawn (gone from the sim, drawn as something else, or everything on a
/// `full_rebuild`) and the ids to spawn, which the caller inserts. A loaded
/// city reuses slotmap ids: without the rebuild and kind checks a new
/// ferry kept the old city's freighter under the same id.
pub(super) fn reconcile<K: Copy + Eq + Hash, V: Copy + PartialEq>(drawn: &mut HashMap<K, (Entity, V)>, live: impl Iterator<Item = (K, V)>, full_rebuild: bool) -> (Vec<Entity>, Vec<(K, V)>) {
    let mut despawn: Vec<Entity> = Vec::new();
    if full_rebuild {
        despawn.extend(drawn.drain().map(|(_, (e, _))| e));
    }
    let mut keep: HashSet<K> = HashSet::new();
    let mut spawn = Vec::new();
    for (k, v) in live {
        keep.insert(k);
        match drawn.get(&k) {
            Some((_, was)) if *was == v => {}
            Some(&(e, _)) => {
                despawn.push(e);
                drawn.remove(&k);
                spawn.push((k, v));
            }
            None => spawn.push((k, v)),
        }
    }
    drawn.retain(|k, (e, _)| {
        let alive = keep.contains(k);
        if !alive {
            despawn.push(*e);
        }
        alive
    });
    (despawn, spawn)
}

/// The map alone (its parameters and rivers): what the water sheet and
/// the ground tiles' colours are built from.
pub(super) fn map_signature(w: &World) -> u64 {
    let mut h = DefaultHasher::new();
    format!("{:?}", w.landscape.params).hash(&mut h);
    w.landscape.rivers.len().hash(&mut h);
    w.landscape.is_flat().hash(&mut h);
    // [r4-tiles] Land bought grows the ground and the water sheet.
    w.landscape.land_half().to_bits().hash(&mut h);
    h.finish()
}

/// `cleared`: [`LandscapeRender::cleared_key`].
pub(super) fn landscape_signature(w: &World, cleared: u64) -> u64 {
    let mut h = DefaultHasher::new();
    w.landscape.params.seed.hash(&mut h);
    format!("{:?}", w.landscape.params.preset).hash(&mut h);
    w.landscape.rivers.len().hash(&mut h);
    w.landscape.tiles.hash(&mut h);
    w.roads.version.hash(&mut h);
    // [r32-edit] The ground regraded with the roads as they were (a zoning
    // implement keeps the roads' version: their meshes stay).
    w.ground.version().hash(&mut h);
    w.lots.len().hash(&mut h);
    w.ports.ports.len().hash(&mut h);
    w.buildings.values().filter(|b| b.plant.is_some()).count().hash(&mut h);
    w.landscape.is_flat().hash(&mut h);
    w.relief.hash(&mut h);
    // [dams] A wall drawn or awaited redraws the works.
    w.dams.version.hash(&mut h);
    // [p2-look] A strip mine's pit is cut out of the ground, [r43-surf] and
    // the sand gives way to docks, jetties and quays.
    nd_procgen::holes::holes_key(w).hash(&mut h);
    // [r19-feat1] A dock site's pier grows a stage.
    nd_procgen::terrain::dock_sites_key(w).hash(&mut h);
    // [r43-land] The gullies keep off whatever is built or planned
    // (`heightfield::open_country`): zones, cleared ground, pylons.
    (w.cable.version, w.zones.len(), cleared).hash(&mut h);
    h.finish()
}

/// [r38-load] A landscape's ground, water, works and far land, built and
/// turned into meshes, ready to spawn; and what else the renderers would
/// work out first in the frame the city comes in.
pub(super) struct GroundReady {
    tiles: nd_procgen::terrain::LandscapeTiles,
    /// Each tile's mesh, in order (None: an empty tile).
    tile_meshes: Vec<Option<Mesh>>,
    drawn: nd_procgen::drawn_ground::DrawnGround,
    water: Option<Mesh>,
    works: WorkPieces,
    far: Option<super::far::FarBuilt>,
    /// [r43-land] The country drawn from above.
    pictures: super::weathering::LandPictures,
    /// The vehicle models the city drives that were not drawn before.
    pub(super) vehicles: Vec<super::vehicles::NewVariant>,
    /// Every building's style.
    pub(super) styles: StyleBook,
}

/// [r38-load] Build all of `w`'s ground (None: told to stop).
pub(super) fn build_ground(w: &World, rules: &nd_procgen::BuildingRules, palette: &nd_procgen::Palette, known: &HashSet<nd_sim::VehicleModel>, handles: &bevy::asset::AssetHandleProvider, halt: &(dyn Fn() -> bool + Sync)) -> Option<GroundReady> {
    std::thread::scope(|s| {
        let styles = s.spawn(|| {
            let mut book = StyleBook::default();
            book.refresh(w, rules);
            book
        });
        let vehicles = s.spawn(|| super::vehicles::new_variants(w, palette, known, handles));
        let land = build_land(w, palette, halt);
        let (styles, vehicles) = (styles.join().expect("styles"), vehicles.join().expect("vehicle models"));
        land.map(|g| GroundReady { styles, vehicles, ..g })
    })
}

/// [r43-land] The open country around `w`'s map, drawn from above: from its
/// natural ground, so nothing the city builds changes it.
pub(super) fn wild_map(w: &World, palette: &nd_procgen::Palette) -> nd_procgen::terrain::wild_ground::WildMap {
    let t0 = std::time::Instant::now();
    let far = nd_procgen::horizon::FarLand::new(&w.landscape);
    let cfg = terrain_config(w);
    let hills = nd_procgen::flat_height(&cfg);
    let flat = w.landscape.is_flat();
    let half = if flat { cfg.half_size } else { w.landscape.land_half() };
    let height = |p: SVec2| nd_procgen::horizon::land_height(&far, if flat { hills(p) } else { w.landscape.height(p) }, p);
    let m = nd_procgen::terrain::wild_ground::WildMap::build(&far, &height, half, palette);
    info!("land: the country drawn in {:.0} ms, {} MB", t0.elapsed().as_secs_f32() * 1000.0, m.bytes() >> 20);
    m
}

fn build_land(w: &World, palette: &nd_procgen::Palette, halt: &(dyn Fn() -> bool + Sync)) -> Option<GroundReady> {
    let tiles = nd_procgen::terrain::LandscapeTiles::new(w, palette, 8.0);
    if halt() {
        return None;
    }
    let data: Vec<&nd_procgen::MeshData> = (0..tiles.len()).map(|t| tiles.mesh(t)).filter(|m| !m.is_empty()).collect();
    let mut made = super::mesh_util::to_meshes(&data, true).into_iter();
    let tile_meshes = (0..tiles.len()).map(|t| (!tiles.mesh(t).is_empty()).then(|| made.next().expect("one mesh a tile"))).collect();
    if halt() {
        return None;
    }
    let drawn = tiles.drawn(w);
    let sheet = nd_procgen::terrain::build_water(w, palette);
    let water = (!sheet.is_empty()).then(|| to_mesh(&sheet, false));
    if halt() {
        return None;
    }
    let works = build_works(w, palette, &TerrainProbe::new(w), &HashSet::new(), halt)?;
    let far = super::far::build_far(w, palette, super::far::seam_of(w, palette, Some(&tiles))?, halt);
    if halt() {
        return None;
    }
    let pictures = super::weathering::LandPictures::of(&wild_map(w, palette));
    Some(GroundReady { pictures, tiles, tile_meshes, drawn, water, works, far, vehicles: Vec::new(), styles: StyleBook::default() })
}

/// The ground of a landscape (graded to the roads and lots), the water
/// sheet, and the bridges, piers, weirs and vents. The ground and works are
/// redrawn when roads, lots, docks or plants change, since the ground is
/// graded to them, but only the ground's tiles that moved; the water only
/// when the map (or the palette) does.
#[allow(clippy::too_many_arguments)]
pub(super) fn sync_landscape(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    sim: Res<Sim>,
    assets: Res<GameAssets>,
    mats: Res<Materials>,
    mut state: ResMut<LandscapeRender>,
    terrain: Query<Entity, With<TerrainTag>>,
    water: Query<Entity, With<WaterTag>>,
    (lighting, shore, mut stats): (Res<Lighting>, Res<super::coast_look::ShoreProps>, ResMut<RenderStats>),
    mut water_mats: ResMut<Assets<super::water_look::WaterMaterial>>,
    mut water_look: ResMut<super::water_look::WaterLook>,
    (mut images, mut weather_mats): (ResMut<Assets<Image>>, ResMut<Assets<super::weathering::WeatherMaterial>>),
) {
    let _t = crate::frame_stats::span("sync_landscape");
    let w = &sim.world;
    let fresh = !assets.palette_changed && !sim.full_rebuild;
    let cleared = state.cleared_key(w);
    let counters = (sim.generation, w.landscape.version(), w.roads.version, w.lots.version(), w.ports.ports.len(), w.buildings.version(), w.relief, w.dams.version, nd_procgen::terrain::dock_sites_key(w) ^ nd_procgen::terrain::coast::afloat_key(w), w.ground.version());
    if state.gate.same((counters, (w.cable.version, w.zones.len(), cleared))) && state.signature.is_some() && fresh {
        return;
    }
    let sig = landscape_signature(w, cleared);
    if state.signature == Some(sig) && !assets.palette_changed && !sim.full_rebuild {
        return;
    }
    let over = state.coast_version;
    state.signature = Some(sig);
    state.coast_version += 1;
    state.shore_ready = None;
    let map = map_signature(w);
    let fresh = assets.palette_changed || sim.full_rebuild;
    let state = &mut *state;
    if w.landscape.is_flat() {
        despawn_all(&mut commands, &water);
        despawn_all(&mut commands, &terrain);
        state.water_signature = None;
        state.ahead.drop_all();
        state.tiles = None;
        state.tile_ents.clear();
        state.coast_moved += 1;
        nd_procgen::drawn_ground::clear();
        // No terrain or water to draw, but viaducts and flyovers the
        // player built stand on the flat ground.
        let known = state.works.keys().copied().collect();
        let works = if w.relief { build_works(w, &assets.palette, &TerrainProbe::new(w), &known, &|| false).expect("never halted") } else { Vec::new() };
        state.show_works(&mut commands, &mut meshes, &mats, works);
        return;
    }
    // The ground: every tile afresh for a new map or palette, else only
    // the tiles the edit moved.
    let dirt = mats.surface(Surface::Dirt);
    let spawn_tile = |commands: &mut Commands, meshes: &mut Assets<Mesh>, m: Mesh| commands.spawn((Mesh3d(meshes.add(m)), MeshMaterial3d(dirt.clone()), Transform::IDENTITY, TerrainTag, super::weathering::Weathered(Surface::Dirt), super::weathering::LandGround)).id();
    let reuse = !fresh && state.water_signature == Some(map);
    let sim_ground = std::env::var_os("ND_SIM_GROUND").is_some();
    // [r38-load] A new city's, built off the frame.
    if let Some(mut g) = state.ready.take().filter(|_| sim.full_rebuild) {
        despawn_all(&mut commands, &terrain);
        state.ahead.drop_all();
        state.tile_ents = g.tile_meshes.drain(..).map(|m| m.map(|m| spawn_tile(&mut commands, &mut meshes, m))).collect();
        state.tiles = Some(Arc::new(g.tiles));
        state.coast_moved += 1;
        g.pictures.lay(&mats, &mut images, &mut weather_mats);
        if sim_ground {
            nd_procgen::drawn_ground::clear();
        } else {
            nd_procgen::drawn_ground::install(g.drawn);
        }
        state.water_signature = Some(map);
        despawn_all(&mut commands, &water);
        if let Some(m) = g.water {
            commands.spawn((Mesh3d(meshes.add(m)), MeshMaterial3d(water_look.material(&mut water_mats)), Transform::IDENTITY, NotShadowCaster, WaterTag));
        }
        for e in state.works.drain().flat_map(|(_, ents)| ents) {
            commands.entity(e).despawn();
        }
        state.show_works(&mut commands, &mut meshes, &mats, g.works);
        state.far_ready = g.far;
        return;
    }
    // [r44-ground] The update made while the batch waited, if it is this
    // ground's; else (a player's edit) here and now.
    let made = state.ahead.ready.take().filter(|(_, seen)| reuse && seen.signature == sig && seen.over == over).map(|(u, _)| u);
    stats.ground_runs[usize::from(made.is_none())] += 1;
    let shown = state.shown(shore.lie(lighting.nature == NatureDetail::Off)).filter(|_| reuse);
    match made.or_else(|| shown.map(|shown| build_update(w, &assets.palette, &shown, &|| false).expect("never halted"))) {
        Some(GroundUpdate { plan, tile_meshes, drawn, works, shore }) => {
            state.ahead.drop_all();
            [stats.ground_runs[2], stats.ground_runs[3]] = [plan.meshes().len(), works.iter().filter(|p| p.1.is_some()).count()];
            let tiles = Arc::get_mut(state.tiles.as_mut().expect("an update of them")).expect("no job holds them");
            state.coast_moved += u64::from(plan.moves_coast());
            let changed = tiles.apply(plan);
            state.regraded.extend(changed.iter().map(|&t| tiles.bounds(t)));
            for (t, m) in changed.into_iter().zip(tile_meshes) {
                let e = m.map(|m| spawn_tile(&mut commands, &mut meshes, m));
                if let Some(old) = std::mem::replace(&mut state.tile_ents[t], e) {
                    commands.entity(old).despawn();
                }
            }
            // [r16-ground] What is drawn is what things are set on
            // (`ND_SIM_GROUND=1`: on the sim's ground, as before, to compare).
            if sim_ground {
                nd_procgen::drawn_ground::clear();
            } else {
                nd_procgen::drawn_ground::install(drawn);
            }
            state.show_works(&mut commands, &mut meshes, &mats, works);
            state.shore_ready = shore;
        }
        None => {
            state.ahead.drop_all();
            despawn_all(&mut commands, &terrain);
            let tiles = nd_procgen::terrain::LandscapeTiles::new(w, &assets.palette, 8.0);
            let data: Vec<&MeshData> = (0..tiles.len()).map(|t| tiles.mesh(t)).filter(|m| !m.is_empty()).collect();
            let mut made = super::mesh_util::to_meshes(&data, true).into_iter();
            state.tile_ents = (0..tiles.len()).map(|t| (!tiles.mesh(t).is_empty()).then(|| spawn_tile(&mut commands, &mut meshes, made.next().expect("one mesh a tile")))).collect();
            if sim_ground {
                nd_procgen::drawn_ground::clear();
            } else {
                nd_procgen::drawn_ground::install(tiles.drawn(w));
            }
            state.tiles = Some(Arc::new(tiles));
            state.coast_moved += 1;
            super::weathering::LandPictures::of(&wild_map(w, &assets.palette)).lay(&mats, &mut images, &mut weather_mats);
            for e in state.works.drain().flat_map(|(_, ents)| ents) {
                commands.entity(e).despawn();
            }
            let works = build_works(w, &assets.palette, &TerrainProbe::new(w), &HashSet::new(), &|| false).expect("never halted");
            state.show_works(&mut commands, &mut meshes, &mats, works);
        }
    }
    if state.water_signature != Some(map) || fresh {
        state.water_signature = Some(map);
        despawn_all(&mut commands, &water);
        // [r15-water] The water surface shader (`water_look`).
        let water_mat = water_look.material(&mut water_mats);
        let sheet = nd_procgen::terrain::build_water(w, &assets.palette);
        if !sheet.is_empty() {
            commands.spawn((Mesh3d(meshes.add(to_mesh(&sheet, false))), MeshMaterial3d(water_mat), Transform::IDENTITY, NotShadowCaster, WaterTag));
        }
    }
}

/// [economy] The ship kinds in `ship_meshes` order.
pub(super) const SHIP_KINDS: [nd_sim::ShipKind; 6] = [nd_sim::ShipKind::Freighter, nd_sim::ShipKind::Ferry, nd_sim::ShipKind::FishingBoat, nd_sim::ShipKind::Yacht, nd_sim::ShipKind::Sailboat, nd_sim::ShipKind::CarFerry];

/// Freighters, ferries and (economy) boats along their routes, blended between ticks.
#[allow(clippy::too_many_arguments)]
pub(super) fn sync_ships(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    sim: Res<Sim>,
    assets: Res<GameAssets>,
    mats: Res<Materials>,
    mut state: ResMut<LandscapeRender>,
    mut bm: ResMut<super::boxes::BoxMeshes>,
    mut decks: Local<HashMap<nd_sim::ports::ShipId, (Vec<nd_sim::containers::BoxId>, Vec<Entity>)>>,
    mut detail: Local<Option<Handle<Mesh>>>,
    mut ferry_detail: Local<Option<Handle<Mesh>>>,
    mut q: Query<&mut Transform, With<ShipTag>>,
) {
    let _t = crate::frame_stats::span("sync_ships");
    let ships = &sim.world.ports.ships;
    if ships.is_empty() && state.ships.is_empty() {
        decks.clear();
        return;
    }
    // [r8] A freighter's hull carries through-cargo aft only; the real
    // boxes it brings and takes stand on its forward bays.
    let handles = state
        .ship_meshes
        .get_or_insert_with(|| SHIP_KINDS.map(|k| meshes.add(shared_mesh(&if k == nd_sim::ShipKind::Freighter { nd_procgen::terrain::freighter_hull_mesh(&assets.palette) } else { nd_procgen::terrain::boat_mesh(k, &assets.palette) }, true))))
        .clone();
    let (despawn, spawn) = reconcile(&mut state.ships, ships.iter().map(|(id, s)| (id, s.kind)), sim.full_rebuild);
    for e in despawn {
        commands.entity(e).despawn();
    }
    for (id, kind) in spawn {
        let mesh = handles[SHIP_KINDS.iter().position(|k| *k == kind).unwrap_or(1)].clone();
        let e = commands.spawn((Mesh3d(mesh), MeshMaterial3d(mats.surface(Surface::Panel)), Transform::IDENTITY, ShipTag)).id();
        // [r19-port2] (Harvey F12) A freighter's close-up dressing (bow,
        // bridge windows, funnel, lifeboats, rails), only within the near band.
        if kind == nd_sim::ShipKind::Freighter {
            let d = detail.get_or_insert_with(|| meshes.add(shared_mesh(&nd_procgen::terrain::freighter_detail_mesh(&assets.palette), true))).clone();
            commands.spawn((Mesh3d(d), MeshMaterial3d(mats.surface(Surface::Panel)), Transform::IDENTITY, super::mesh_util::band_range(nd_procgen::DetailBand::Near, false), ChildOf(e)));
        }
        // [r19-flagsR] (Harvey's flag FL12: the ferry looked blocky) A
        // passenger ferry's close-up dressing, near band only.
        if kind == nd_sim::ShipKind::Ferry {
            let d = ferry_detail.get_or_insert_with(|| meshes.add(shared_mesh(&nd_procgen::terrain::ferry_detail_mesh(&assets.palette), true))).clone();
            commands.spawn((Mesh3d(d), MeshMaterial3d(mats.surface(Surface::Panel)), Transform::IDENTITY, super::mesh_util::band_range(nd_procgen::DetailBand::Near, false), ChildOf(e)));
        }
        state.ships.insert(id, (e, kind));
        decks.remove(&id);
    }
    // [r8] The real boxes aboard each freighter, on its deck, as children
    // of the hull (redrawn when what is aboard changes).
    {
        let w = &sim.world;
        let day = w.clock.day() as i64;
        decks.retain(|id, _| state.ships.contains_key(id));
        let slots = nd_procgen::terrain::freighter_deck_slots();
        for (id, (hull, kind)) in state.ships.iter() {
            if *kind != nd_sim::ShipKind::Freighter {
                continue;
            }
            let aboard = w.ship_deck(*id);
            if decks.get(id).is_some_and(|d| d.0 == aboard) {
                continue;
            }
            if let Some((_, ents)) = decks.remove(id) {
                for e in ents {
                    commands.entity(e).despawn();
                }
            }
            // [r19-port] (Harvey F16: "all of the containers switch colors
            // without anything happening") Each box keeps its place on the
            // deck while the crane works: the deck is laid out for the whole
            // list it is working (the imports, then the exports), and a box
            // lifted off leaves its slot empty instead of every box behind
            // it moving up one (which repainted the deck at every move).
            let manifest = w.ship_manifest(*id);
            let faces: Vec<nd_sim::containers::BoxFace> = manifest.iter().filter_map(|b| w.containers.boxes.get(*b).map(|r| r.face(*b, day))).collect();
            let mut ents = Vec::new();
            for (k, at, yaw) in super::boxes::lay_out(&faces, &slots) {
                if !aboard.contains(&faces[k].id) {
                    continue;
                }
                let parts = bm.get(&mut meshes, &assets.palette, &faces[k]);
                let tf = Transform::from_translation(at).with_rotation(Quat::from_rotation_y(-yaw));
                ents.push(super::boxes::spawn_real_box(&mut commands, &mats, &parts, tf, super::boxes::BoxTag { id: faces[k].id, face: faces[k], offset: Vec3::ZERO }, ChildOf(*hull), ShipBoxTag));
            }
            decks.insert(*id, (aboard, ents));
        }
    }
    let f = sim.frac();
    for (id, (e, _)) in state.ships.iter() {
        let Some(ship) = ships.get(*id) else { continue };
        let _ = f;
        let (p, dir) = ship.drawn(f);
        if let Ok(mut tf) = q.get_mut(*e) {
            tf.translation = Vec3::new(p.x, nd_sim::landscape::WATER_LEVEL, p.y);
            tf.rotation = Quat::from_rotation_y(-dir.y.atan2(dir.x));
        }
    }
}

/// [berthing] The quay cranes at work: over each shipping port with a
/// freighter at its berth, the trolley runs along the boom and the
/// spreader goes down and up, landing the ship's imports on the quay and
/// loading the city's exports (`nd_sim::ports::crane_work`).
#[allow(clippy::type_complexity)]
#[allow(clippy::too_many_arguments)]
pub(super) fn sync_port_cranes(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    sim: Res<Sim>,
    assets: Res<GameAssets>,
    mats: Res<Materials>,
    mut state: ResMut<LandscapeRender>,
    mut box_meshes: Local<Vec<Handle<Mesh>>>,
    mut bm: ResMut<super::boxes::BoxMeshes>,
    mut hooked: Local<HashMap<nd_sim::ports::PortId, (nd_sim::containers::BoxId, Entity)>>,
    mut q: Query<(&mut Transform, &mut Visibility, &mut Mesh3d), With<CraneGear>>,
    mut boxes_q: Query<&mut Transform, (With<QuayBoxTag>, Without<CraneGear>)>,
) {
    let _t = crate::frame_stats::span("sync_port_cranes");
    let w = &sim.world;
    if sim.full_rebuild {
        hooked.clear();
    }
    if sim.full_rebuild {
        for (_, ents) in state.cranes.drain() {
            for e in ents {
                commands.entity(e).despawn();
            }
        }
    }
    let gone: Vec<nd_sim::ports::PortId> = state.cranes.keys().copied().filter(|p| w.ports.ports.get(*p).is_none_or(|p| p.kind != nd_sim::ports::PortKind::ShippingPort || p.site)).collect();
    for p in gone {
        if let Some(ents) = state.cranes.remove(&p) {
            for e in ents {
                commands.entity(e).despawn();
            }
        }
    }
    // [r4] (K33) The box on the spreader is the town's standard forty-foot
    // container, in one of several lines' colours by move: length across
    // the boom (z), its roof just under the spreader.
    if box_meshes.is_empty() {
        for k in 0..BOX_PAINTS {
            let g = nd_procgen::container_geometry(true, nd_procgen::BoxLook::Dry, 0xB0C5 + k as u64 * 31, 0.3, &assets.palette);
            let mut m = MeshData::default();
            for (_, part) in g.iter() {
                m.append_transformed(part, Vec3::new(0.0, -0.2 - nd_procgen::CONTAINER_H, 0.0), std::f32::consts::FRAC_PI_2);
            }
            box_meshes.push(meshes.add(shared_mesh(&m, true)));
        }
    }
    let f = sim.frac();
    let day = w.clock.day() as i64;
    let mut keep: std::collections::HashSet<nd_sim::ports::PortId> = std::collections::HashSet::new();
    for (pid, port) in w.ports.ports.iter().filter(|(_, p)| p.kind == nd_sim::ports::PortKind::ShippingPort) {
        // [r19-port] (F12) The freighter alongside (a second one may be
        // waiting off the berth).
        let ship = port.building.and_then(|b| w.ports.ships.iter().filter(|(_, s)| s.port == b && s.kind == nd_sim::ShipKind::Freighter).max_by_key(|(_, s)| s.docked));
        let work = ship.and_then(|(_, s)| nd_sim::ports::crane_work(port, s, f));
        // [r8] The box on the spreader is the record the sim is moving.
        let real = ship.zip(work).and_then(|((sid, _), c)| w.quay_crane_box(sid, c.n)).filter(|b| w.containers.boxes.contains_key(*b));
        let Some(c) = work else {
            if let Some(ents) = state.cranes.get(&pid) {
                for e in ents {
                    if let Ok((_, mut v, _)) = q.get_mut(*e) {
                        *v = Visibility::Hidden;
                    }
                }
            }
            continue;
        };
        if !state.cranes.contains_key(&pid) {
            let hs = state.crane_meshes.get_or_insert_with(|| crane_meshes(&mut meshes)).clone();
            let mat = mats.surface(Surface::Panel);
            let ents = [0, 1, 2, 3].map(|k| commands.spawn((Mesh3d(if k == 3 { box_meshes[0].clone() } else { hs[k].clone() }), MeshMaterial3d(if k == 3 { mats.surface(Surface::Container) } else { mat.clone() }), super::offstage(), NotShadowCaster, CraneGear)).id());
            state.cranes.insert(pid, ents);
            continue;
        }
        let ents = state.cranes[&pid];
        let yaw = Quat::from_rotation_y(-port.seaward.y.atan2(port.seaward.x));
        if let Some(b) = real.filter(|_| c.carrying) {
            keep.insert(pid);
            if hooked.get(&pid).is_none_or(|h| h.0 != b) {
                if let Some((_, e)) = hooked.remove(&pid) {
                    commands.entity(e).despawn();
                }
                let face = w.containers.boxes[b].face(b, day);
                let parts = bm.get(&mut meshes, &assets.palette, &face);
                let e = super::boxes::spawn_real_box(&mut commands, &mats, &parts, super::offstage(), super::boxes::BoxTag { id: b, face, offset: Vec3::ZERO }, (), QuayBoxTag);
                hooked.insert(pid, (b, e));
            }
        }
        let low = match c.low {
            nd_sim::ports::CraneEnd::Ship => CRANE_LOW_SHIP,
            nd_sim::ports::CraneEnd::Quay => CRANE_LOW_QUAY,
        };
        let top = CRANE_TROLLEY_Y - 1.0;
        let hook = top - (top - low) * c.drop;
        let at = |y: f32| Vec3::new(c.trolley.x, y, c.trolley.y);
        let poses = [(at(CRANE_TROLLEY_Y), Vec3::ONE, true), (at(top), Vec3::new(1.0, (top - hook).max(0.01), 1.0), true), (at(hook), Vec3::ONE, true), (at(hook), Vec3::ONE, c.carrying)];
        for (k, e) in ents.iter().enumerate() {
            if let Ok((mut tf, mut v, mut m)) = q.get_mut(*e) {
                tf.translation = poses[k].0;
                tf.rotation = yaw;
                tf.scale = poses[k].1;
                *v = if poses[k].2 { Visibility::Inherited } else { Visibility::Hidden };
                if k == 3 {
                    // A generic box only for a ship with no records (an
                    // older save's); else the real one hangs there.
                    if real.is_some() {
                        *v = Visibility::Hidden;
                    }
                    let want = &box_meshes[(c.n as usize + pid_salt(pid)) % box_meshes.len()];
                    if m.0 != *want {
                        m.0 = want.clone();
                    }
                }
            }
        }
        if let Some(&(_, e)) = hooked.get(&pid).filter(|_| real.is_some() && c.carrying) {
            if let Ok(mut tf) = boxes_q.get_mut(e) {
                let hook = poses[2].0;
                tf.translation = hook - Vec3::Y * (0.2 + nd_procgen::CONTAINER_H);
                tf.rotation = yaw * Quat::from_rotation_y(std::f32::consts::FRAC_PI_2);
            }
        }
    }
    let drop: Vec<nd_sim::ports::PortId> = hooked.keys().copied().filter(|p| !keep.contains(p)).collect();
    for p in drop {
        if let Some((_, e)) = hooked.remove(&p) {
            commands.entity(e).despawn();
        }
    }
}

/// [r8] A real box on a freighter's deck.
#[derive(Component, Clone)]
pub(super) struct ShipBoxTag;

/// [r8] The real box hanging from a quay crane's spreader.
#[derive(Component, Clone)]
pub(super) struct QuayBoxTag;

fn pid_salt(p: nd_sim::ports::PortId) -> usize {
    (slotmap::Key::data(&p).as_ffi() % 7) as usize
}

#[cfg(test)]
mod reconcile_tests {
    use super::*;

    fn e(n: u32) -> Entity {
        Entity::from_raw_u32(n).unwrap()
    }

    /// [fix/review-app] A reloaded city reuses ids: the drawn entities must
    /// not survive a `full_rebuild`, and an id drawn as another kind is
    /// redrawn even without one (the ship that kept the old city's model).
    #[test]
    fn reloaded_ids_are_redrawn() {
        let mut drawn: HashMap<u32, (Entity, char)> = HashMap::new();
        let (gone, spawn) = reconcile(&mut drawn, [(1, 'f'), (2, 'y')].into_iter(), false);
        assert!(gone.is_empty());
        assert_eq!(spawn, vec![(1, 'f'), (2, 'y')]);
        drawn.insert(1, (e(10), 'f'));
        drawn.insert(2, (e(11), 'y'));
        // Steady state: nothing to do.
        let (gone, spawn) = reconcile(&mut drawn, [(1, 'f'), (2, 'y')].into_iter(), false);
        assert!(gone.is_empty() && spawn.is_empty());
        // Same id, other kind; 2 gone.
        let (gone, spawn) = reconcile(&mut drawn, [(1, 's')].into_iter(), false);
        assert_eq!(gone.len(), 2);
        assert_eq!(spawn, vec![(1, 's')]);
        assert!(drawn.is_empty());
        // A load with the same ids and kinds still redraws everything.
        drawn.insert(1, (e(12), 's'));
        let (gone, spawn) = reconcile(&mut drawn, [(1, 's')].into_iter(), true);
        assert_eq!(gone, vec![e(12)]);
        assert_eq!(spawn, vec![(1, 's')]);
    }

    /// [r43-land] The ground is drawn again for all the drawn gullies keep
    /// off: a zone, a cable line's pylons, ground cleared outside the lots.
    #[test]
    fn the_ground_follows_all_its_gullies_keep_off() {
        let mut w = World::new(nd_sim::WorldConfig::default());
        let key = |w: &World| landscape_signature(w, w.cleared_ground_key());
        let mut seen = vec![key(&w)];
        w.add_gesture(nd_sim::Gesture::Zone { polygon: vec![SVec2::new(300.0, 300.0), SVec2::new(400.0, 300.0), SVec2::new(400.0, 400.0)], land_use: nd_sim::LandUse::Residential });
        w.implement();
        assert!(!w.zones.is_empty());
        seen.push(key(&w));
        w.cable.version += 1;
        seen.push(key(&w));
        seen.push(landscape_signature(&w, w.cleared_ground_key() ^ 1));
        assert!(seen.windows(2).all(|s| s[0] != s[1]), "{seen:?}");
    }
}

/// [r15-freight] A quay crane's boom out over the water.
#[derive(Component)]
pub(super) struct CraneBoom;

/// [r15-freight] The booms drawn: per shipping port its boom and tip light,
/// and the boom's angle up from level now (radians).
#[derive(Default)]
pub(super) struct BoomState {
    booms: HashMap<nd_sim::ports::PortId, ([Entity; 2], f32)>,
    meshes: Option<[Handle<Mesh>; 2]>,
}

/// [r15-freight] How far a quay crane's boom stands raised with no ship
/// alongside (radians up from level; a real one goes up 70-80 degrees so
/// ships pass), how fast it moves (radians a second) and its height.
const BOOM_RAISED: f32 = 1.3;
const BOOM_SPEED: f32 = 0.12;
const BOOM_Y: f32 = 31.0;

/// [r15-freight] (photo 2026-11-20 F6) Each shipping port's quay crane boom,
/// from its hinge over the seaward legs out over the berth, no further than
/// a quay crane reaches (`nd_sim::ports::Port::crane_hinge`): level while a
/// freighter lies alongside, raised otherwise, moving between the two.
pub(super) fn sync_port_booms(mut commands: Commands, mut meshes: ResMut<Assets<Mesh>>, sim: Res<Sim>, assets: Res<GameAssets>, mats: Res<Materials>, time: Res<Time>, mut state: Local<BoomState>, mut q: Query<&mut Transform, With<CraneBoom>>) {
    let _t = crate::frame_stats::span("sync_port_booms");
    let w = &sim.world;
    if sim.full_rebuild {
        for (_, (ents, _)) in state.booms.drain() {
            for e in ents {
                commands.entity(e).despawn();
            }
        }
    }
    let gone: Vec<nd_sim::ports::PortId> = state.booms.keys().copied().filter(|p| w.ports.ports.get(*p).is_none_or(|p| p.kind != nd_sim::ports::PortKind::ShippingPort || p.site)).collect();
    for p in gone {
        if let Some((ents, _)) = state.booms.remove(&p) {
            for e in ents {
                commands.entity(e).despawn();
            }
        }
    }
    if state.meshes.is_none() {
        // A lattice boom one metre long along +x from the hinge (scaled to
        // its length): two side girders, a top chord and the tip light.
        let paint = rgba(assets.palette.metal_paint(0));
        let mut m = MeshData::default();
        for z in [-0.85f32, 0.85] {
            m.boxed(Vec3::new(0.5, 0.0, z), Vec3::new(1.0, 1.4, 0.4), 0.0, paint);
        }
        m.boxed(Vec3::new(0.5, 0.75, 0.0), Vec3::new(1.0, 0.2, 2.1), 0.0, paint);
        let mut light = MeshData::default();
        light.boxed(Vec3::ZERO, Vec3::splat(0.6), 0.0, rgba(assets.palette.aviation_light));
        state.meshes = Some([meshes.add(shared_mesh(&m, true)), meshes.add(shared_mesh(&light, true))]);
    }
    let [boom_mesh, light_mesh] = state.meshes.clone().unwrap();
    let dt = time.delta_secs().min(0.25);
    // [r19-feat1] No boom on a port still a building site.
    for (pid, port) in w.ports.ports.iter().filter(|(_, p)| p.kind == nd_sim::ports::PortKind::ShippingPort && !p.site) {
        let alongside = port.building.is_some_and(|b| w.ports.ships.values().any(|s| s.port == b && s.kind == nd_sim::ShipKind::Freighter && s.docked));
        let target = if alongside { 0.0 } else { BOOM_RAISED };
        let entry = state.booms.entry(pid).or_insert_with(|| {
            let a = commands.spawn((Mesh3d(boom_mesh.clone()), MeshMaterial3d(mats.surface(Surface::Metal)), Transform::default(), CraneBoom)).id();
            let b = commands.spawn((Mesh3d(light_mesh.clone()), MeshMaterial3d(mats.surface(Surface::Glow)), Transform::default(), NotShadowCaster, CraneBoom)).id();
            ([a, b], target)
        });
        let step = BOOM_SPEED * dt;
        entry.1 += (target - entry.1).clamp(-step, step);
        let (hinge, len) = port.crane_hinge();
        let tilt = entry.1;
        let rot = Quat::from_rotation_y(-port.seaward.y.atan2(port.seaward.x)) * Quat::from_rotation_z(tilt);
        let h3 = Vec3::new(hinge.x, BOOM_Y, hinge.y);
        let tip = h3 + rot * Vec3::X * len;
        let [a, b] = entry.0;
        if let Ok(mut tf) = q.get_mut(a) {
            *tf = Transform { translation: h3, rotation: rot, scale: Vec3::new(len, 1.0, 1.0) };
        }
        if let Ok(mut tf) = q.get_mut(b) {
            *tf = Transform::from_translation(tip + rot * Vec3::Y * 0.8);
        }
    }
}
