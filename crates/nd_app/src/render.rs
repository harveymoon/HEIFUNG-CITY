//! Turns simulation state into Bevy entities. Static geometry (terrain,
//! streets, lot ground, project preview) is rebuilt as whole meshes when it
//! changes; buildings and vacant-lot dressing are batched per [`CHUNK`]-metre
//! cell, one mesh per surface per cell, and a cell is rebuilt when anything in
//! it changes; citizens and cars are small shared meshes moved every frame.
//!
//! Every [`Surface`] has a material with a procedurally generated, seamlessly
//! tiling colour texture and normal map. Meshes carry world-scale UVs, so the
//! same brick texture lines up across a whole facade.

use bevy::asset::RenderAssetUsages;
use bevy::image::{Image, ImageAddressMode, ImageFilterMode, ImageSampler, ImageSamplerDescriptor};
use bevy::light::{GlobalAmbientLight, NotShadowCaster, NotShadowReceiver};
use bevy::camera::visibility::VisibilityRange;
use bevy::math::Affine2;
use bevy::mesh::{Indices, PrimitiveTopology};
use bevy::pbr::DistanceFog;
use bevy::prelude::*;
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};
use nd_procgen::street::{signal_posts, StreetInput};
use nd_procgen::{build_terrain, bus_stops, generate_building, generate_vacant, mip_chain, scatter_nature, Extras, Geometry, MeshData, StyleBook, Surface, TerrainConfig};
use nd_sim::traffic::LaneId;
use nd_sim::{BuildingId, CarId, CitizenId, LotId, SimEvent, Vec2 as SVec2, World};
use std::collections::hash_map::DefaultHasher;
use std::collections::{HashMap, HashSet};
use std::hash::{Hash, Hasher};

use crate::assets::GameAssets;
use crate::sim::{Sim, SimSet};
use crate::tools::Selection;

/// Offscreen renders: Build window thumbnails, save pictures.
mod thumbs;
pub use thumbs::Thumbs;
/// [viewer] The building viewer's turntable.
mod turntable;
pub use turntable::{turntable_aspect, Turntable};
mod air;
/// [airport] Airports: the field, its lights, the planes.
mod airport;
/// [districts] The district layer; [tourism] visitors on foot.
mod districts;
/// Emergency vehicles, fires and rubble.
mod emergency;
// [fire-scene] Firefighters, hoses and water at a fire.
mod fire_scene;
mod flames;
/// [land] Police light bars on convoys, bodyguards on foot.
mod convoys;
mod far;
// [fishing] trawlers at their berths and out on the grounds
mod fishing;
/// [layers] Traffic and Crime focus views: the city dimmed, vehicles lit.
mod focus;
mod haze;
/// [r25-stories] Steam from the Empire District's street stacks.
mod street_steam;
// [r34-offroad] The military base: fence, gate, barracks, motor pool, hangars, Chinooks.
mod military;
// [r34-offroad] Dust behind vehicles on dry gravel and dirt.
mod dust;
/// [r5-trash] Gulls over the landfills.
mod gulls;
/// [r19-wild] Wild animals in the open land and the preserves.
mod wildlife;
// [r34-wild] Rock formations on the open land.
mod rocks;
// [r34-wild] Campgrounds, National Parks and brush fires drawn live.
mod wild;
// [dirty-industry] smoke over the dirty plants and the poisoned ground's stain
mod grime;
// [r10-worn-paths] Paths worn by real feet.
mod foot_wear;
mod lot_memory;
// [r12-grime] Soft edges and shader grime.
mod weathering;
// [r36-ground] Near ground detail: grass clumps, flowers, litter, kerb weeds.
mod ground_detail;
// [r12-yards] a household's things round its home, near the camera
pub(crate) mod yards;
pub use yards::YardProp;
/// [climate] Rain, snow and hot-spot steam.
pub mod climate;
/// Drone heat vision (render/heat.rs).
mod heat;
/// Planned roads as holograms of the real thing; the depth view.
pub(crate) mod depth;
mod holo;
pub mod plan_check;
pub use holo::gap_spot;
pub use holo::gap_labels as holo_gap_labels;
/// [plot-hover] The plot under the pointer while placing: outline, light wall, verdict.
mod plot_hover;
pub use plot_hover::{hover_site, plot_hover_label};
mod junction_view;
mod layers;
/// [pt-ux] Parking, Trails and Land density layers.
pub(crate) mod pt_layers;
/// [w1] The Construction layer.
pub mod sites_layer;
/// [r18-hunger] The Hunger layer.
mod hunger_layer;
pub use hunger_layer::{hunger_color, hunger_summary, seller_color, STARVING_COLOR};
mod people_layers;
mod route_view;
pub use route_view::{route_summary, RouteMode, Subject as RouteSubject};
pub use people_layers::{cause_color, concern_color, people_color, people_summary, HomeRow, PeopleMap, LONG_COMMUTE, SHORT_COMMUTE, SICK_DAYS};
/// [r18-power] The Power layer.
mod power_layer;
pub use power_layer::{power_summary, supply_color, BATTERY_COLOR, CUT_AT_WORST_COLOR, FOOD_COLOR, PLANT_COLOR};
pub use pt_layers::{availability_color as parking_color, site_label as waste_site_label, trash_color, TRASH_SITE_COLOR, park_access_color, park_access_summary, Mover as TrailMover, PARK_ACCESS_FAR};
mod lights;
/// [chase-cam] What stands between the chase camera and its subject, cut away.
mod cutaway;
// [pt-visual] moored boats and beach boardwalks
mod waterside;
/// [r18-water] The residents' private boats and their home docks.
mod boats;
/// [look] Graphics quality, camera effects (SSAO, TAA, volumetric fog,
/// reflections of the sky) and the frame-rate throttler.
mod look;
pub use look::{Graphics, QualitySetting, ToneCurve};
/// The one material swapper heat vision and the focus views share.
mod swap;
/// [layers] Map view: a flat street map with names and pins.
mod mapview;
pub use focus::{POLICE_GLOW, TRAFFIC_BLUE};
pub use layers::{danger_color, people_danger_color, LoadGizmos, XrayGizmos, PEOPLE_HIT, PEOPLE_NEAR};
pub use nights::road_wear_color;
pub use foot_wear::{pave_wear as foot_pave_wear, PAVE_FULL as FOOT_PAVE_FULL, PAVE_START as FOOT_PAVE_START};
pub use mapview::{zone_tint as map_zone_tint, PIN_KEY as MAP_PIN_KEY, ROAD_KEY as MAP_ROAD_KEY};
/// The sky dome: light pollution at night, glare round the sun by day.
mod sky;
/// [r22-sky] Clouds, their shadows and the fog layer.
pub mod clouds;
mod street_look;
/// [looks] Citizens drawn with their own look.
mod people;
/// [r17-people] Near figures: the detailed, walking person close to the camera.
mod far_walk;
mod near_people;
mod people_rig;
/// [r45-people] Everyone else drawn: visitors, fans, bathers, crews.
mod stand_ins;
pub use people::MESH_CAP as PEOPLE_MESH_CAP;
mod stunts;
/// [events] Rave lights, race markers, road cracks and the road condition layer.
mod nights;
mod survey;
/// [subway] Metro tunnels and trains in the Underground view.
mod subway;
/// [cable] Cable car stations, pylons, ropes and cabins.
mod cable;
/// [society] Camps, RVs and overflowing bins.
mod society;
/// [r5-layered] Markets, hawkers, lock-ups and courts under the raised roads.
mod undercroft;
/// [social] Murals and community gardens.
mod social;
/// [dirty-industry] Clean-up crews digging out contaminated ground.
mod cleanup;
mod solar;
mod turbines;
/// [r25-viewdeck] Observatory domes that open at night and turn.
pub(crate) mod observatory;
/// [rail-crossing] Level crossing lamps and barrier arms.
mod crossings;
/// [taxis] Cabs in their yards, at ranks and kerbs; yard signs.
mod taxis;
/// [r14-foodtrucks] Food trucks at the kerb.
mod food_trucks;
/// [waterfront] Private jetties off waterfront lots.
mod shore;
/// [r31-island] (PT31-6) The hour's beach crowd drawn with today's figure.
mod beach_crowd;

// [refactor/app] render.rs split into these modules (review 3.1).
mod mesh_util;
/// Embedded texture sets as GPU images.
mod dds;
mod chunk_jobs;
/// [r21-lod] Building chunks' far version, merged per cell, by distance.
mod far_lod;
/// [r11-adopt-frames] Merged map cells (skid row, the trash) drawn on the async pool.
mod cell_jobs;
/// [r38-load] A new city's first drawing, spread over frames.
pub(crate) mod first_build;
// [r40-view] BH-18: a camera's new look waits for its pipelines.
mod pipeline_hold;
mod materials;
mod daylight;
mod ground;
mod ground_ahead;
// [r42-look] The forest floor: litter and undergrowth.
mod undergrowth;
mod streets;
mod preview;
mod lots;
mod buildings;
/// [games] Stadium game days: crowds, teams, parked away fans.
mod games;
/// [airlift] The heavy-lift helicopter lifting stuck vehicles away.
mod airlift;
// [r36-trees] The leaf cards' and bark's material (wind, tint, crossfade).
mod foliage;
/// [r46-trees] The city's plants, near and far; the cards the far ones are;
/// the models and pictures of both.
mod plants;
mod far_trees;
mod tree_book;
mod reset;
mod citizens;
pub(crate) use observatory::forget_city as forget_drawn_city;
mod vehicles;
// [r31-vehicles] (PT31-4) The steering model that poses road vehicles.
mod vehicle_pose;
// [r18-detail] Cars parked on lots and decks as vehicles.
mod lot_cars;
// [r17-cars] One paint material for every vehicle body.
mod car_paint;
mod close_cars;
mod near_cars;
mod fresh_children;
pub(crate) mod show_cars;
mod switch_lamps;
mod street_mirror;
mod street_lit;
mod street_lit_src;
/// [r5-drive] The player's car in Drive mode.
mod drive_car;
mod parked;
// [bike-parking] Racks, loops and parked bikes.
mod bike_racks;
/// [r18-ferries] Lorries in a terminal's lanes for the car ferry.
mod ferry_lanes;
mod overlays;
mod trains;
mod freight;
/// [K34] Real shipping containers in the depots, and their numbers close up.
mod boxes;
/// [r8] The depots' straddle carriers moving the real boxes.
mod carriers;
mod landscape;
/// [r46-boats] What all drawn boats share: their looks, the people aboard, lamps.
mod fleet;
/// Freighters and ferries.
mod ships;
/// [r15-water] The water surface shader.
mod water_look;
/// [r43-surf] The coast's map and waves, for the water and the ground.
mod coast_look;
/// [r4-tiles] The Land for sale layer's outlines.
pub mod land_tiles;
mod lift;
pub(crate) use self::mesh_util::*;
use self::materials::*;
pub(crate) use self::daylight::*;
use self::ground::*;
use self::streets::*;
use self::preview::*;
use self::lots::*;
pub(crate) use self::buildings::*;
use self::first_build::{fresh, turn, Turn};
use self::reset::*;
use self::citizens::*;
pub(crate) use self::vehicles::*;
use self::parked::*;
use self::bike_racks::*;
pub(crate) use self::overlays::*;
use self::trains::*;
use self::landscape::*;
use self::ships::{sync_ferries, sync_freighters, ShipTag};
pub(crate) use self::lift::*;

/// Side of the square cells that buildings and vacant-lot dressing are
/// batched into. Wide enough that a few hundred buildings become a few dozen
/// meshes per surface, small enough that one changed building regenerates a
/// street block rather than the whole city.
const CHUNK: f32 = 128.0;

/// Cell index of a world position on the [`CHUNK`] grid.
type ChunkKey = (i32, i32);

fn chunk_of(p: SVec2) -> ChunkKey {
    ((p.x / CHUNK).floor() as i32, (p.y / CHUNK).floor() as i32)
}

#[derive(Component)]
struct SunTag;
#[derive(Component)]
struct TerrainTag;
#[derive(Component, Clone)]
struct ScatterTag;
#[derive(Component, Clone)]
struct RoadsTag;
/// The zoning layer over the lots (outlines and washes): laid on the ground
/// by `lift_spawned`.
#[derive(Component, Clone)]
struct LotsTag;
/// Park layouts, one set of entities per park lot.
#[derive(Component, Clone)]
struct ParkTag;
/// Vacant-lot dressing, batched per chunk.
#[derive(Component, Clone)]
struct VacantTag;
#[derive(Component)]
#[require(depth::Shown = depth::surface_mark())]
struct PreviewTag;
/// The Road tool's roundabout under the pointer: what stamping it would do.
#[derive(Component)]
#[require(depth::Shown = depth::mark())]
struct RingPreviewTag;
#[derive(Component)]
struct SignalTag(LaneId);
/// [pedestrians] A walk lamp: intersection and approach (it also carries a
/// `SignalTag` with no lane, so it is lifted and despawned with the rest).
#[derive(Component)]
struct PedSignalTag(usize, usize);
/// Lane arrows at junction approaches (follow `LaneNetwork::arrows_version`).
#[derive(Component, Clone)]
struct LaneArrowsTag;
#[derive(Component)]
#[require(depth::Shown = depth::both())]
struct OverlayTag;
#[derive(Component)]
struct PathsTag;
/// [walk-networks] The Walk networks layer's mesh.
#[derive(Component)]
#[require(depth::Shown = depth::both())]
struct WalkNetTag;
#[derive(Component, Clone)]
struct TransitTag;
/// [tolls] Toll booth meshes, set on the road's height by `lift_spawned`.
#[derive(Component, Clone)]
struct TollTag;
/// Marker only: which train an entity belongs to is tracked in
/// [`RenderState::trains`], so the tag carries no id.
#[derive(Component)]
#[require(depth::Shown = depth::both())]
struct TrainTag;

/// One chunk's worth of building geometry. Which buildings a mesh holds is
/// tracked in [`RenderState::building_chunks`]; selection and inspection go
/// through the sim's lots, never through mesh entities, so no id is needed.
#[derive(Component, Clone)]
pub struct BuildingTag;
/// Movers are looked up through the maps in [`RenderState`], so these tags
/// are plain markers for the per-frame transform queries.
#[derive(Component)]
pub struct CitizenTag;
/// [pt-transit] A citizen waiting on a metro platform: the Underground view
/// shows them (`depth`).
#[derive(Component)]
pub struct PlatformTag;
#[derive(Component)]
pub struct CarTag;
/// [render] A car's body, lights or glow, and whether the car is in a
/// tunnel (`World::car_in_tunnel`): it shows in the Underground view then
/// and not above ground (`depth`).
#[derive(Component, Default)]
pub struct InTunnel(pub bool);

/// A mover that sets its own height (cars, from the road they are on);
/// `lift_movers` leaves it alone.
#[derive(Component)]
pub struct SelfLifted;

/// How far a selected mover (a person, a car, an emergency unit) is lifted
/// off the road to stand out.
pub(crate) const SELECTED_LIFT: f32 = 0.4;

/// [fix/review-app] The movers the selection lifts: a person (and the car
/// they drive), a car or bus, an emergency unit. One exhaustive match, so a
/// new `Selection` kind has to say here whether it lifts anything (a
/// selected ambulance used to be lifted by nobody: its generic car is
/// hidden and the unit body ignored the selection).
#[derive(Clone, Copy, Default, PartialEq, Debug)]
pub(crate) struct Lifts {
    pub citizen: Option<nd_sim::CitizenId>,
    pub car: Option<CarId>,
    pub unit: Option<nd_sim::UnitId>,
}

pub(crate) fn lifts(sel: Selection) -> Lifts {
    match sel {
        Selection::Citizen(c) => Lifts { citizen: Some(c), ..Default::default() },
        Selection::Car(c) => Lifts { car: Some(c), ..Default::default() },
        Selection::Unit(u) => Lifts { unit: Some(u), ..Default::default() },
        // Outlined by their own gizmos or meshes, not lifted.
        Selection::None | Selection::Building(_) | Selection::Parked(_) | Selection::Toll(_) | Selection::Bot(_) | Selection::Train(_) | Selection::Metro(_) | Selection::Road(_) | Selection::Ship(_) | Selection::Drone(_) | Selection::Rv(_) | Selection::Box(_) | Selection::FoodTruck(_) | Selection::Boat(_) | Selection::Machine(_) => Lifts::default(),
    }
}

/// [r45-cars] What the selection lifts now: nothing for a photograph.
#[derive(bevy::ecs::system::SystemParam)]
pub(crate) struct LiftedNow<'w> {
    selection: Res<'w, Selection>,
    flags: Res<'w, crate::ui::UiFlags>,
}

impl LiftedNow<'_> {
    pub(crate) fn get(&self) -> Lifts {
        if self.flags.photo_mode { Lifts::default() } else { lifts(*self.selection) }
    }
}

/// Where a mover is spawned before its first pose: far below the map.
/// Spawns go through `Commands`, so the frame's pose systems cannot see the
/// new entity yet; spawned at `Transform::IDENTITY` it would flash for a
/// frame at the world origin (the centre of the main junction).
pub(crate) fn offstage() -> Transform {
    Transform::from_xyz(0.0, -10_000.0, 0.0)
}

/// The meshes of one chunk and what they were built from.
#[derive(Default)]
struct ChunkMeshes {
    entities: Vec<Entity>,
    /// [r46-trees] Its plants.
    grove: Option<plants::Planted>,
    /// Base and detail together.
    triangles: usize,
    /// [r4-style] The chunk's detail cells: where they are and how much.
    detail: Vec<DetailCell>,
}

/// [r4-style] One detail cell's layer: the centre its distance range is
/// measured from, its layer and its triangles.
struct DetailCell {
    at: Vec3,
    lod: nd_procgen::Lod,
    triangles: usize,
}

#[derive(Resource, Default)]
struct RenderState {
    roads_version: u64,
    lanes_version: u64,
    /// [footbridge] Hash of the crosswalks footbridges replaced, as the
    /// streets (their paint) and the walk lamps were last drawn for.
    closed_roads: u64,
    closed_signals: u64,
    /// What the project holograms were built for: plan version, parcels
    /// version, whether parked projects are shown.
    preview_key: Option<(u64, u64, bool, bool)>,
    arrows_version: u64,
    /// [refactor/app] What the lane arrows were last built from when they
    /// came out empty (a network with no arrows draws nothing, and the
    /// version check alone rebuilt it every frame).
    arrows_empty: Gate<(u64, u64, u64, u64, u64, bool)>,
    /// [refactor/app] Likewise for bus stops: routes with no stop drawn.
    transit_empty: Gate<(u64, u64, u64)>,
    /// What the lot ground meshes were built for: lot and zone counts, roads
    /// version, zoning overlay, and a hash of every lot's built/park/
    /// landlocked state.
    lots_signature: Option<(usize, usize, u64, bool, u64)>,
    /// [refactor/app] The counters `lots_signature` was hashed under.
    lots_gate: Gate<(u64, u64, u64, usize, u64, bool, bool, u64)>,
    /// [r11-adopt-frames] The lot fills by chunk: what each was built from
    /// (`lots::fill_hashes`) and its entity; a lot built on or cleared
    /// redraws its chunk only (one mesh for the city was made again and set
    /// on the ground vertex by vertex, ~20 ms at 38,000 people, with each
    /// lot built on).
    lot_fills: HashMap<ChunkKey, (u64, Option<Entity>)>,
    /// The zoning layer's glow and wash, drawn whole.
    lot_overlays: Vec<Entity>,
    /// [refactor/app] The lots version the parks, and the lots and land
    /// value versions the vacant dressing, were last checked against.
    parks_gate: Gate<(u64, u64, u64)>,
    vacant_gate: Gate<(u64, u64, u64, u64, u64, u64, usize, usize, u64, u64)>,
    /// Park lots drawn, with a hash of the layout and polygon they show.
    parks: HashMap<LotId, (u64, Vec<Entity>)>,
    /// Vacant dressing per chunk, with a hash of the lots and land-value
    /// buckets it was generated from.
    vacant_chunks: HashMap<ChunkKey, (u64, Vec<Entity>)>,
    /// Roads version and zone count the open-ground scatter was built for.
    scatter_signature: Option<(u64, usize, u64, u64, u64)>,
    /// Which chunk each drawn building sits in, so a changed or removed
    /// building can mark its chunk dirty.
    /// [r10-chunk-hitch] With the layer of the chunk it is drawn in.
    building_chunks: HashMap<BuildingId, chunk_jobs::LayerKey>,
    /// Solar and wind plants drawn, by lot centre: a plant coming, changing
    /// or going redraws the fields round it (see [`plant_field`]).
    plant_sites: HashMap<BuildingId, SVec2>,
    /// [r11-lot-memory] The lot history the building layers were drawn
    /// with: the generation, its version and the day they were checked
    /// under, and each trace's fade stage (`lot_memory::changed_layers`).
    memory_gate: Gate<(u64, u64, u64)>,
    memory_drawn: HashMap<u32, lot_memory::Mark>,
    chunks: HashMap<chunk_jobs::LayerKey, ChunkMeshes>,
    /// [r21-lod] The settled chunks' far meshes, merged per far cell.
    far: far_lod::FarCells,
    /// [r7-sim-thread] Building chunks waiting to be regenerated: a few a
    /// frame (`CHUNK_BUDGET`), so a batch of sim ticks that touched a dozen
    /// blocks costs a dozen short frames, not one long one.
    /// [r10-chunk-hitch] Layers now, and only when the async pool is not
    /// building them (see `chunk_jobs`).
    pending_chunks: std::collections::HashSet<chunk_jobs::LayerKey>,
    /// [r10-chunk-hitch] When each layer waiting for a redraw was first
    /// marked, for the lag in `status.render.chunks`.
    chunk_dirty_since: HashMap<chunk_jobs::LayerKey, std::time::Instant>,
    /// [r10-chunk-hitch] Chunks being built on the async pool.
    chunk_jobs: HashMap<ChunkKey, chunk_jobs::Job>,
    /// [r10-chunk-hitch] The rules and palette the jobs draw with.
    draw_kit: Option<std::sync::Arc<chunk_jobs::DrawKit>>,
    citizens: nd_sim::hash::FastMap<CitizenId, Entity>,
    cars: HashMap<CarId, [Entity; 2]>,
    overlay_version: u64,
    overlay_shown: bool,
    paths_version: u64,
    paths_shown: bool,
    /// [walk-networks] What the Walk networks layer was drawn for.
    walknet_key: (u64, u64),
    walknet_shown: bool,
    transit_version: u64,
    /// [tolls] `Tolls::version` the booths were last drawn for (+1, so 0 is "never").
    toll_version: u64,
    trains: HashMap<nd_sim::TrainId, Vec<Entity>>,
    /// Quantised sun elevation the lighting was last written for.
    daylight_key: Option<i32>,
    /// Quantised glow strength last written to the shared Glow material.
    glow_key: Option<i32>,
}

/// [refactor/app] The sim version counters a hashed signature was last
/// worked out under. While they stay put the signature cannot have moved,
/// so a renderer skips hashing the whole world (lots, parks, the
/// landscape) every frame and hashes only when a counter moves.
#[derive(Default)]
pub(crate) struct Gate<K>(Option<K>);

impl<K: PartialEq> Gate<K> {
    /// True when `key` is the one passed last time; remembers it.
    pub(crate) fn same(&mut self, key: K) -> bool {
        let same = self.0.as_ref() == Some(&key);
        self.0 = Some(key);
        same
    }
}


/// Renderer statistics shown in the UI.
#[derive(Resource, Default)]
pub struct RenderStats {
    /// [r39-roads] What the Underground view is drawing, while it is up.
    pub underground: Option<depth::SeenBelow>,
    /// [r36-ground] The near ground detail: holders of sites, built meshes,
    /// their triangles, builds under way.
    pub ground_detail: [usize; 4],
    /// Building meshes alive: one per non-empty surface per chunk.
    pub building_entities: usize,
    pub street_triangles: usize,
    pub building_triangles: usize,
    /// [looks] Figure meshes cached, people outdoors, distinct looks among
    /// them, figures built over the run and borrowed this frame.
    pub people_meshes: usize,
    pub people_visible: usize,
    pub people_looks_visible: usize,
    pub people_built: usize,
    pub people_borrowed: usize,
    /// [r17-people] Near figures drawn, their triangles, those lent (drawn
    /// or out of view), near looks cached and built over the run.
    pub people_near: usize,
    /// [r45-people] Those at the closest level among them.
    pub people_closest: usize,
    pub people_near_tris: usize,
    pub people_near_lent: usize,
    pub people_near_meshes: usize,
    pub people_near_built: usize,
    /// [look] The graphics tier in force, the frame time and the effects.
    pub graphics: Graphics,
    /// [chase-cam] Scenery meshes wearing the cutting material now.
    pub cut_meshes: usize,
    /// [r4-style] Building detail triangles generated per layer (mid,
    /// near), and those within their layer's distance range of the camera
    /// now (the rest are not drawn).
    pub detail_triangles: [usize; 3],
    pub detail_in_range: [usize; 3],
    /// [r10-chunk-hitch] Building chunk regeneration since the start.
    pub chunks: ChunkStats,
    /// [r12-yards] Households' things on screen, and the homes they are at.
    pub yard_props: usize,
    pub yard_homes: usize,
    /// [r13-detail] Mesh entities drawn by the main camera last frame (a
    /// draw-call count before Bevy's batching), and those of them under a
    /// distance band (`VisibilityRange`: the close-up detail).
    pub visible_meshes: usize,
    pub visible_detail_meshes: usize,
    /// [r21-lod] Building triangles in the meshes drawn last frame (both
    /// sides of a crossfade count), the near base meshes and far cell
    /// meshes drawn, and the far cells: [cells, meshes, triangles].
    pub building_tris_drawn: usize,
    pub building_drawn: [[usize; 2]; 5],
    pub far: [usize; 3],
    /// [r17-cars] Vehicles drawn last frame: far and near models,
    /// their triangles, and the distinct meshes among them (batches).
    pub vehicles: vehicles::VehicleDrawStats,
    /// [r19-wild] The open-land forests: plants, tiles; and the wild animals
    /// drawn now.
    pub forest: [usize; 2],
    /// [r46-trees] All plants of the city (the forests' among them).
    pub plants: plants::PlantCount,
    /// [r46-trees] The picture book (`tree_book`): plant models with a place in
    /// it, pages in use, megabytes on the graphics card.
    pub tree_book: (usize, usize, f32),
    pub wildlife: usize,
    /// [r19-wild] Animal mesh entities the main camera drew last frame (draw
    /// items before Bevy's batching) and their triangles.
    pub animals_drawn: [usize; 2],
    /// [r42-look] The undergrowth clumps drawn last frame and their triangles.
    pub undergrowth: [usize; 2],
    /// [r34-wild] Rock formations: formations, pieces, far pieces, tiles;
    /// and how many of each formation.
    pub rocks: [usize; 4],
    /// [r34-wild] Rock placements run and whole-map candidate scans since the start.
    pub rock_runs: [usize; 2],
    /// [r44-ground] The ground's redraws: made ahead of their batch, made in
    /// the frame; and what the last one drew again: tiles, pieces of the works.
    pub ground_runs: [usize; 4],
    pub rock_kinds: Vec<(String, usize)>,
    pub rock_samples: Vec<(String, [f32; 2])>,
    /// [r34-wild] The wild drawn: static meshes, camp meshes, flames shown, lights lit.
    pub wild: [usize; 4],
}

/// [r10-chunk-hitch] What redrew building chunks and what it cost, counted
/// since the start (`status.render.chunks`; diff two replies for a rate).
#[derive(Default, Clone)]
pub struct ChunkStats {
    /// Buildings that marked their chunk for a redraw, by cause.
    pub causes: std::collections::BTreeMap<&'static str, u64>,
    /// Chunk layers regenerated, and their generation time (procgen and
    /// meshes; on the async pool when it builds them).
    pub rebuilt: u64,
    pub gen_ms: f64,
    /// The slowest single chunk, and the most main-thread time
    /// `sync_buildings` took in one frame.
    pub chunk_ms_max: f32,
    pub frame_ms_max: f32,
    /// Chunks put off to a later frame (each frame a chunk waited counts).
    pub deferred: u64,
    /// Waiting now.
    pub pending: usize,
    /// From a chunk being marked to its new meshes being spawned: summed
    /// over `rebuilt` (for the mean) and the longest.
    pub lag_ms: f64,
    pub lag_ms_max: f32,
    /// Jobs on the async pool now, jobs recalled by an edit (started
    /// again), and the last full redraw (a load, a new palette), ms.
    pub jobs: usize,
    pub abandoned: u64,
    pub full_ms: f32,
}

pub struct RenderPlugin;

impl Plugin for RenderPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<people::PeopleRender>();
        app.add_plugins(thumbs::ThumbsPlugin);
        app.add_plugins(depth::DepthPlugin);
        app.add_plugins(turntable::TurntablePlugin);
        app.add_plugins(pipeline_hold::PipelineHoldPlugin);
        app.init_resource::<RenderState>().init_resource::<VehicleRender>().init_resource::<Overlays>().init_resource::<Lighting>().init_resource::<RenderStats>().add_plugins(MaterialPlugin::<lights::WindowMaterial>::default()).add_plugins(MaterialPlugin::<street_look::PoolMaterial>::default()).add_plugins(MaterialPlugin::<cutaway::CutMaterial>::default()).add_plugins(MaterialPlugin::<weathering::WeatherMaterial>::default()).add_plugins(MaterialPlugin::<water_look::WaterMaterial>::default()).init_resource::<water_look::WaterLook>().add_systems(Startup, water_look::add_water_shader).add_systems(Startup, weathering::add_shader).init_resource::<cutaway::CutState>().add_systems(Startup, cutaway::add_shader).init_resource::<sky::SkyLook>().add_systems(Startup, (lights::add_shader, street_look::add_pool_shader, setup)).add_systems(
            Update,
            (sync_terrain, sync_roads, sync_signals, sync_preview, sync_lots.run_if(turn(Turn::Lots)), sync_parks.run_if(turn(Turn::Parks)), sync_vacant.run_if(turn(Turn::Vacant)), sync_overlay, sync_paths, sync_walk_networks, sync_transit, sync_buildings, sync_citizens, sync_cars.run_if(turn(Turn::Cars)), sync_bots, sync_trains, update_daylight)
                .chain()
                .in_set(SimSet::Sync),
        );
        app.add_systems(Update, sync_lane_arrows.in_set(SimSet::Sync).after(sync_signals).before(lift_spawned));
        app.add_systems(Update, sync_tolls.in_set(SimSet::Sync).after(sync_roads).before(lift_spawned));
        app.add_systems(Update, sync_ring_preview.in_set(SimSet::Sync).after(sync_preview).before(lift_spawned));
        app.add_systems(Update, (holo::sync_draw_hologram, (plan_check::sync_plan_check, holo::sync_plan_holograms).chain()).in_set(SimSet::Sync).after(sync_preview).after(sync_landscape).before(lift_spawned));
        // [r19-hills] The way up a hill for the road being drawn.
        app.add_systems(Update, holo::sync_hill_offer.in_set(SimSet::Sync).after(holo::sync_draw_hologram).before(lift_spawned));
        app.add_systems(Update, (holo::sync_tunnel_hints, holo::ghost_centre_lines).in_set(SimSet::Sync));
        app.add_systems(Update, (subway::sync_metro_tunnels, subway::sync_metro_trains).in_set(SimSet::Sync).after(sync_trains));
        app.add_systems(Update, beach_crowd::sync_beach_crowd.in_set(SimSet::Sync).after(sync_citizens).before(lift_spawned));
        app.add_systems(Update, (turbines::sync_turbines, observatory::sync_observatories, solar::sync_solar, haze::sync_haze, street_steam::sync_street_steam, dust::sync_dust, gulls::sync_gulls, wildlife::sync_wildlife, grime::sync_grime, grime::sync_stain, foot_wear::sync_foot_wear, foot_wear::sync_foot_wear_layer, yards::sync_yards, layers::sync_layers, survey::sync_land_layer, lights::update_window_lights).chain().in_set(SimSet::Sync).after(sync_trains).before(update_daylight));
        app.init_resource::<yards::YardRender>();
        app.init_resource::<climate::SceneClock>().add_systems(Update, climate::tick_scene_clock.in_set(SimSet::Input));
        app.add_systems(Update, (climate::sync_precipitation, climate::sync_steam).in_set(SimSet::Sync).after(sync_landscape));
        // [r17-fixes] Rain and snow fade near the eye (photo F12).
        app.add_plugins(MaterialPlugin::<climate::PrecipMaterial>::default()).add_systems(Startup, climate::add_precip_shader);
        // [r44-ground] The next batch's ground, before the sim's step takes the batch in.
        app.init_resource::<coast_look::ShoreProps>().add_systems(Update, ground_ahead::look_ahead.after(SimSet::Input).before(SimSet::Step));
        app.init_resource::<LandscapeRender>().add_systems(Update, (sync_landscape, sync_scatter.run_if(turn(Turn::Scatter)), lift_spawned, lift_movers).chain().in_set(SimSet::Sync).after(update_daylight));
        // [r46-trees] After everything that plants, and the land's own.
        app.add_systems(Update, (plants::grow, plants::come_and_go, plants::keep_samples).chain().in_set(SimSet::Sync).after(lift_movers));
        app.init_resource::<undergrowth::FloorKit>().add_systems(Update, undergrowth::sync_undergrowth.in_set(SimSet::Sync).after(sync_scatter));
        app.add_systems(Update, water_look::sync_water_look.in_set(SimSet::Sync).after(update_daylight));
        app.init_resource::<coast_look::CoastLook>().add_systems(Update, (coast_look::sync_coast, coast_look::sync_shore_props).in_set(SimSet::Sync).after(sync_landscape));
        // [sweep-visual] The sun's shadow cascades reach as far as the
        // orbit camera looks.
        app.add_systems(Update, sun_cascades_follow_camera);
        // [r46-boats] The ships, ferries first: they set down whose lamps are
        // afloat this frame.
        app.init_resource::<fleet::Fleet>().init_resource::<ships::ShipRender>();
        app.add_systems(Update, (fleet::fit_out, sync_freighters, sync_ferries, fishing::sync_trawlers, boats::sync_private_boats).chain().in_set(SimSet::Sync).after(sync_landscape));
        app.add_systems(Update, boats::sync_home_jetties.in_set(SimSet::Sync).after(sync_landscape));
        // [berthing] The quay cranes working the freighters at the berth.
        app.add_systems(Update, landscape::sync_port_cranes.in_set(SimSet::Sync).after(sync_freighters));
        // [r15-freight] Their booms, lowered over a freighter alongside, else raised.
        app.add_systems(Update, landscape::sync_port_booms.in_set(SimSet::Sync).after(sync_freighters));
        // [horizon] The world past the map out to the horizon: far ground and
        // water, ridges, the towns the ways lead to and their lights. Their
        // materials follow the fog and the night once the fog is set.
        app.init_resource::<far::FarRender>().add_systems(Update, far::sync_far.in_set(SimSet::Sync).after(sync_landscape));
        app.add_systems(PostUpdate, far::update_far_look.after(street_look::sync_fog_reach).after(heat::apply_heat).after(focus::focus_fog));
        // [r34-wild] Rock formations, and which of their levels shows.
        app.init_resource::<wild::WildRender>().add_systems(Update, wild::sync_wild.in_set(SimSet::Sync).after(sync_landscape));
        app.init_resource::<rocks::RockRender>().add_systems(Update, (rocks::sync_rocks, rocks::rocks_lod).chain().in_set(SimSet::Sync).after(sync_landscape));
        app.add_systems(Update, (waterside::sync_moored_boats.after(fleet::fit_out), waterside::sync_boardwalks).in_set(SimSet::Sync).after(sync_landscape));
        // [r5-drive] The player's car, after the cars on the road.
        app.init_resource::<drive_car::DriveCarRender>().add_systems(Update, drive_car::sync_drive_car.after(sync_cars).in_set(SimSet::Sync));
        // [carlife] Cars parked at the kerb, after the cars on the road.
        // [r18-detail] Cars parked on lots and decks stand as vehicles.
        app.add_systems(Update, lot_cars::dress_lot_cars.after(sync_buildings).in_set(SimSet::Sync));
        // [r18-detail] The road vehicles' near wheels turn.
        app.init_resource::<vehicles::WheelRender>().add_systems(Update, vehicles::roll_wheels.after(sync_cars).in_set(SimSet::Sync));
        app.init_resource::<ParkedRender>().add_systems(Update, sync_parked_cars.after(sync_cars).before(lift_movers).in_set(SimSet::Sync));
        // [bike-parking] Bikes at their racks and loops.
        app.init_resource::<BikeRackRender>().add_systems(Update, (sync_bike_racks, sync_pole_bikes, dress_bikes, close_bikes).chain().after(sync_buildings).in_set(SimSet::Sync));
        // [r18-ferries] Lorries waiting in the lanes for the car ferry.
        app.init_resource::<ferry_lanes::FerryLaneRender>().add_systems(Update, ferry_lanes::sync_ferry_lanes.after(sync_cars).before(lift_movers).in_set(SimSet::Sync));
        // [taxis] Cabs standing in yards, at ranks and kerbs.
        app.init_resource::<taxis::TaxiRender>().add_systems(Update, taxis::sync_taxis.after(sync_cars).before(lift_movers).in_set(SimSet::Sync));
        // [r14-foodtrucks] Food trucks at the kerb, open or not.
        app.init_resource::<food_trucks::FoodTruckRender>().add_systems(Update, food_trucks::sync_food_trucks.after(sync_cars).before(lift_movers).in_set(SimSet::Sync));
        // Units standing, the engines' ladders, fires and rubble.
        app.add_systems(Update, emergency::sync_emergency.after(sync_cars).before(lift_movers).in_set(SimSet::Sync));
        // [r45-cars] Cabs' signs and warning lamps.
        app.add_systems(Update, switch_lamps::switch_lamps.after(sync_cars).in_set(SimSet::Sync));
        app.add_systems(Update, emergency::hurt_markers.in_set(SimSet::Sync));
        app.add_systems(Update, fire_scene::sync_fire_scene.after(emergency::sync_emergency).in_set(SimSet::Sync));
        // [r45-fire] What those and the wild put on the stage: flames, smoke, water.
        app.init_resource::<flames::Stage>()
            .add_plugins(MaterialPlugin::<flames::FireMaterial>::default())
            .add_systems(Startup, (flames::add_shader, flames::setup))
            .add_systems(Update, flames::play.in_set(SimSet::Sync).after(fire_scene::sync_fire_scene).after(wild::sync_wild).after(update_daylight));
        // [driving] Tyre smoke, skid marks, wrecks and tows.
        app.add_systems(Update, (stunts::sync_stunts, stunts::puff_smoke).chain().after(sync_cars).before(lift_movers).in_set(SimSet::Sync));
        // [land] billionaires' convoys and bodyguards
        app.init_resource::<convoys::ConvoyRender>().add_systems(Update, convoys::sync_convoys.after(sync_cars).before(lift_movers).in_set(SimSet::Sync));
        // [events]
        app.add_systems(Update, (nights::sync_road_wear, nights::sync_raves, nights::race_gizmos).in_set(SimSet::Sync).after(sync_cars).before(lift_movers));
        // [society] Skid row and the trash.
        app.init_resource::<society::SocietyRender>().add_systems(Update, society::sync_society.after(sync_vacant).before(update_daylight).in_set(SimSet::Sync));
        // [r5-layered] Life under the raised roads, and its sodium light at night.
        app.init_resource::<undercroft::UndercroftRender>()
            .add_systems(Update, undercroft::sync_undercroft.after(sync_vacant).before(update_daylight).in_set(SimSet::Sync))
            .add_systems(Update, undercroft::sync_under_lights.after(update_daylight).in_set(SimSet::Sync));
        // [waterfront] jetties, piers and pontoons off the waterfront lots
        app.init_resource::<shore::JettyRender>().add_systems(Update, shore::sync_jetties.after(sync_vacant).before(update_daylight).in_set(SimSet::Sync));
        app.add_systems(Update, shore::sync_coasters.in_set(SimSet::Sync).after(update_daylight));
        // [social] Murals and gardens.
        app.init_resource::<social::SocialRender>().add_systems(Update, social::sync_social.run_if(turn(Turn::Social)).after(sync_vacant).after(sync_buildings).before(update_daylight).in_set(SimSet::Sync));
        // [dirty-industry] Clean-up crews.
        app.init_resource::<cleanup::CleanupRender>().add_systems(Update, cleanup::sync_cleanup.after(sync_vacant).before(update_daylight).in_set(SimSet::Sync));
        // [cable] Gondolas and aerial tramways, over the buildings they clear.
        app.init_resource::<cable::CableRender>().add_systems(Update, cable::sync_cable.after(sync_buildings).before(update_daylight).in_set(SimSet::Sync));
        // Drone taxis and helicopters, after the buildings whose pads they land on.
        app.init_resource::<air::AirState>().add_systems(Update, air::sync_air.after(sync_buildings).after(sync_cars).before(lift_movers).in_set(SimSet::Sync));
        app.init_resource::<airport::AirportRender>().add_systems(Update, airport::sync_airports.after(sync_buildings).after(sync_cars).before(lift_movers).in_set(SimSet::Sync));
        app.add_systems(Update, check_car_bodies.after(lift_movers).in_set(SimSet::Sync));
        // [rail-crossing] Level crossing gear: flashing lamps, swinging arms.
        // [r4] (K33) Containers on the freight trains and the yard cranes.
        app.init_resource::<freight::ContainerMeshes>().init_resource::<freight::FreightRender>().add_systems(Update, freight::sync_freight.after(sync_trains).before(update_daylight).in_set(SimSet::Sync));
        // [K34] The depots' real boxes, numbers close up, and where they are for picking.
        app.init_resource::<boxes::BoxMeshes>().init_resource::<boxes::DepotBoxRender>().init_resource::<boxes::NumberRender>().init_resource::<carriers::CarrierRender>().add_systems(Update, (boxes::sync_depot_boxes.after(freight::sync_freight), carriers::sync_carriers.after(boxes::sync_depot_boxes), boxes::box_numbers.after(carriers::sync_carriers), boxes::box_spots.after(boxes::box_numbers)).before(update_daylight).in_set(SimSet::Sync));
        app.add_systems(Update, crossings::sync_crossings.after(sync_trains).before(update_daylight).in_set(SimSet::Sync));
        // [pt-visual] The crossings' red light on the road at night.
        app.add_systems(Update, crossings::sync_crossing_lights.after(update_daylight).in_set(SimSet::Sync));
        app.add_systems(Update, sky::sync_sky.after(update_daylight).in_set(SimSet::Sync));
        // [r22-sky] Clouds over the city and the fog layer (the fog's packing
        // is written by `sync_fog_reach` in PostUpdate).
        clouds::register_pbr_functions(app);
        // [r36-tex] The surfaces' anti-tiling and macro variation.
        materials::register_pbr_fragment(app);
        app.init_resource::<clouds::CloudSky>()
            .add_plugins(MaterialPlugin::<clouds::CloudMaterial>::default())
            .add_systems(Startup, clouds::add_cloud_shader)
            .add_systems(Update, clouds::sync_clouds.after(update_daylight).after(climate::tick_scene_clock).in_set(SimSet::Sync));
        // [look] Street lamps that light the road at night, wet roads in
        // the rain, and the fog's reach by climate and weather.
        app.init_resource::<street_look::StreetLamps>()
            .add_systems(Update, (street_look::gather_lot_lamps, street_look::sync_lamp_lights, street_look::sync_lamp_pools).chain().after(update_daylight).after(boats::sync_private_boats).in_set(SimSet::Sync))
            .init_resource::<street_look::GroundWet>()
            .add_systems(Update, street_look::sync_wet_roads.after(update_daylight).in_set(SimSet::Sync))
            .add_systems(PostUpdate, street_look::sync_fog_reach.before(heat::apply_heat));
        // Tower cranes slewing on building sites.
        app.add_systems(Update, animate_cranes.after(sync_buildings).in_set(SimSet::Sync));
        app.add_systems(Update, buildings::detail_stats.after(sync_buildings).in_set(SimSet::Sync));
        app.add_systems(Update, buildings::mesh_stats);
        app.add_systems(Update, (far_lod::sync_far_cells, far_lod::switch_cells, far_lod::detail_shadows, far_lod::mover_shadows).chain().after(sync_buildings).in_set(SimSet::Sync));
        // [r17-cars] The car paint, its night and rain, and the vehicles' draw counts.
        app.add_plugins(MaterialPlugin::<car_paint::CarPaintMaterial>::default());
        app.add_systems(Startup, (car_paint::add_shader, car_paint::setup_car_paint));
        app.add_systems(Update, (car_paint::sync_car_paint, vehicles::vehicle_draw_stats));
        // [r45-cars] The houses their paint mirrors, and the closest cars'
        // cabins, clear windows and the people in them.
        app.init_resource::<street_mirror::StreetMirror>().add_systems(Update, street_mirror::sync_street_mirror.after(sync_buildings).in_set(SimSet::Sync));
        app.init_resource::<show_cars::VehicleShow>().add_systems(Update, show_cars::sync_vehicle_show.before(lift_movers).in_set(SimSet::Sync));
        app.add_observer(fresh_children::mark_parents);
        app.add_systems(Startup, close_cars::ready_the_glass.after(car_paint::setup_car_paint));
        app.init_resource::<near_cars::NearCars>().add_systems(Update, near_cars::sync_near_cars.after(sync_cars).before(vehicles::roll_wheels).in_set(SimSet::Sync));
        app.init_resource::<close_cars::CloseCars>().add_systems(Update, close_cars::sync_close_cars.after(vehicles::roll_wheels).in_set(SimSet::Sync));
        app.add_systems(Update, games::sync_game_days.after(sync_buildings).in_set(SimSet::Sync));
        app.add_systems(Update, airlift::sync_airlifts.in_set(SimSet::Sync));
        app.init_resource::<military::BaseRender>().add_systems(Update, military::sync_military.after(sync_buildings).in_set(SimSet::Sync));
        app.add_plugins(heat::HeatPlugin);
        // [layers] Focus views swap materials before heat vision does (heat wins).
        app.init_resource::<swap::SwapState>().add_systems(PostUpdate, (focus::focus_fog.before(heat::apply_heat), focus::focus_lines, swap::swap_materials));
        // [chase-cam] After the swapper: it only ever sees the originals.
        app.add_systems(PostUpdate, cutaway::apply_cutaway.after(swap::swap_materials));
        // [r12-grime] The weathered meshes' twins shown or hidden; the
        // weathering materials kept like their surfaces.
        app.add_systems(PostUpdate, (weathering::sync_weather_materials, weathering::apply_weathering.before(bevy::camera::visibility::VisibilitySystems::VisibilityPropagate)));
        // [r36-ground] The near ground detail, built round the eye.
        app.add_plugins(MaterialPlugin::<ground_detail::DetailMaterial>::default()).add_systems(Startup, (ground_detail::add_shaders, ground_detail::setup)).add_systems(Update, ground_detail::sync_ground_detail.in_set(SimSet::Sync));
        app.add_plugins(look::LookPlugin);
        app.insert_gizmo_config(layers::XrayGizmos, bevy::gizmos::config::GizmoConfig { depth_bias: -1.0, line: bevy::gizmos::config::GizmoLineConfig { width: 3.0, ..default() }, ..default() });
        app.add_systems(Update, layers::layer_gizmos.in_set(SimSet::Sync).after(lift_movers));
        // [clarity] Traffic load lines and crash markers over everything.
        app.insert_gizmo_config(layers::LoadGizmos, bevy::gizmos::config::GizmoConfig { depth_bias: -1.0, line: bevy::gizmos::config::GizmoLineConfig { width: 5.0, ..default() }, ..default() });
        app.add_systems(Update, layers::load_gizmos.in_set(SimSet::Sync).after(lift_movers));
        app.add_systems(Update, layers::danger_gizmos.in_set(SimSet::Sync).after(lift_movers));
        app.add_systems(Update, layers::people_danger_gizmos.in_set(SimSet::Sync).after(lift_movers));
        app.init_resource::<land_tiles::PickedTile>().add_systems(Update, land_tiles::land_tile_gizmos.in_set(SimSet::Sync).after(lift_movers));
        app.add_systems(Update, walk_network_gizmos.in_set(SimSet::Sync).after(lift_movers));
        app.add_plugins(pt_layers::PtLayersPlugin);
        app.add_plugins(hunger_layer::HungerLayerPlugin);
        app.add_plugins(people_layers::PeopleLayersPlugin);
        app.add_plugins(route_view::RouteViewPlugin);
        app.add_plugins(power_layer::PowerLayerPlugin);
        app.add_plugins(sites_layer::SitesLayerPlugin);
        app.add_plugins(mapview::MapViewPlugin);
        // [r17-people] Near figures, posed on the far ones once those are
        // lifted.
        app.add_plugins((people_rig::PeopleRigPlugin, far_walk::FarPeoplePlugin))
            .init_resource::<near_people::NearPeople>()
            .add_systems(Update, (far_walk::walk_on.after(stand_ins::sync_stand_ins), near_people::sync_near_people, street_lit::sync_street_lit.after(street_mirror::sync_street_mirror)).chain().in_set(SimSet::Sync).after(lift_movers));
        // [r45-people] Whoever is not a citizen on the street, once all who
        // place them have.
        app.init_resource::<stand_ins::StandIns>().add_systems(
            Update,
            stand_ins::sync_stand_ins.in_set(SimSet::Sync).after(lift_movers).after(sync_citizens).after(fire_scene::sync_fire_scene).after(games::sync_game_days).after(boats::sync_private_boats).before(near_people::sync_near_people),
        );
        // [r36-trees] The foliage material on every leaf and bark mesh, the
        // wind, the season and the eye each frame.
        app.add_plugins(MaterialPlugin::<foliage::FoliageMaterial>::default())
            .add_systems(Startup, (foliage::add_shader, foliage::setup.after(setup)))
            .add_systems(PostUpdate, foliage::adopt.before(swap::swap_materials))
            .add_systems(Update, (tree_book::sync_book, foliage::sync_foliage).chain().after(SimSet::Sync));
        // [r46-trees] And the far trees' pictures of them.
        tree_book::plugin(app);
        app.add_plugins(MaterialPlugin::<far_trees::FarTreeMaterial>::default())
            .add_systems(Startup, (far_trees::add_shaders, tree_book::setup, far_trees::setup.after(setup)));
        // [districts] The district layer; [tourism] visitors on foot, after
        // the citizens whose figure cache they share.
        app.init_resource::<districts::DistrictRender>().add_systems(Update, (districts::sync_district_layer, districts::sync_tourists.after(sync_citizens).before(lift_movers)).in_set(SimSet::Sync));
        // After every renderer, before the UI (which may load a city and set
        // the flag again for the next frame's renderers).
        app.add_systems(Update, (clear_full_rebuild.run_if(first_build::ground_in), first_build::finish).chain().after(SimSet::Sync));
        // [r38-load] No renderer runs until a new city's ground is built (on a
        // worker thread), and its meshes go to the graphics card by turns.
        app.init_resource::<first_build::FirstBuild>()
            .configure_sets(Update, SimSet::Sync.run_if(first_build::ground_in))
            .add_systems(Update, first_build::begin.after(crate::assets::follow_climate).before(SimSet::Sync))
            .add_systems(PostUpdate, first_build::meter_meshes.after(bevy::asset::AssetEventSystems).after(bevy::camera::visibility::VisibilitySystems::CalculateBounds));
        // [tools] A label at each spot with no room for a column.
        app.add_systems(bevy_egui::EguiPrimaryContextPass, holo::gap_labels);
        // [r19-hills] Each road point's height while editing.
        app.add_systems(bevy_egui::EguiPrimaryContextPass, holo::point_level_labels);
        // [plot-hover] The plot under the pointer while placing, and its verdict.
        app.init_resource::<plot_hover::PlotHover>().add_plugins(crate::overlay::mesh::MeshOverlayPlugin::<plot_hover::PlotHoverMesh>::default());
        app.add_systems(bevy_egui::EguiPrimaryContextPass, plot_hover::plot_hover_label);
        // [tools] Footbridges, and the Intersection editor's road view.
        app.add_systems(Update, junction_view::sync_footbridges.after(sync_roads).before(lift_spawned).in_set(SimSet::Sync));
    }
}

fn despawn_all<F: bevy::ecs::query::QueryFilter>(commands: &mut Commands, q: &Query<Entity, F>) {
    for e in q.iter() {
        commands.entity(e).despawn();
    }
}
