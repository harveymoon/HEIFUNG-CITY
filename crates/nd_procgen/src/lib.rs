//! Procedural generators. Everything here produces plain mesh data so it can
//! be unit-tested and rendered by any engine.

pub mod buildings;
/// [r17-logos] Company logos: a vector mark per company from its brand seed.
pub mod logo;
/// [r17-logos] The stroke font of wordmarks and ads.
pub mod logo_font;
/// [r17-logos] Billboard and LED-screen ads for the companies in town.
pub mod ads;
/// [climate] Each climate's ground, plants, water, snow and weather looks.
pub mod climate;
/// Colour helpers (`rgba`, `mul`, `mix`, `at`, `pick`).
pub mod color;
/// [rail-crossing] Level crossing posts, lamps and barrier arms.
pub mod crossing;
/// [plants] The hydro plant's arch dam.
pub mod dam;
/// [r13-detail] The one set of distance bands close-up detail is drawn in.
pub mod detail;
/// [r13-detail] The shared small props (bike, trees, bench, bin, planters,
/// washing), built once and used by styles, parks, grounds and yards.
pub mod props;
// [r34-trees] The one tree builder.
pub mod trees;
// [r46-trees]
pub mod leaf_outline;
pub mod tree_models;
pub mod tree_pictures;
/// Named heights and decal depths (what stands proud of what).
pub mod depth;
pub mod footbridge;
/// [r42-bridges] Bridges over water, every kind.
pub mod bridges;
/// A tracked excavator, in its moving parts.
pub mod excavator;
/// Stateless hashes and their salts.
pub mod hash;
// [r5-hillside] storeys stepping down the hill under a building
pub mod hill_plinth;
/// [p2-look] Holes cut through the ground (a strip mine's pit).
pub mod holes;
/// [r16-ground] The ground as drawn, to set things on.
pub mod drawn_ground;
/// [r15-hillside] Lots cut out of the coarse ground mesh, floored at their
/// pads, their sides walled or banked.
pub mod lot_ground;
/// [r15-water] The shore cut out of the ground where it stood over the
/// water, and drawn as quay walls, banks and bed.
pub mod water_edge;
/// [horizon] The world past the map out to the horizon: far ground, water,
/// ridges, the ways on to the neighbouring towns and their skylines.
pub mod horizon;
/// [mapgen] Whole example cities traced through a tensor field.
pub mod citygen;
pub mod lights;
/// [subway] Metro tunnels, platforms and cars for the Underground view.
pub mod metro;
pub mod mesh;
/// [r43-color] What the weather leaves of a paint card's color.
pub mod old_paint;
pub mod overlay;
pub mod par;
pub mod palette;
pub mod preview;
/// [looks] Low-poly people from a citizen's look.
pub mod people;
pub mod people_near;
/// [r45-people] People near and far: body, clothes, poses.
pub mod person;
/// [society] Camps, RVs and overflowing trash.
pub mod society;
/// [social] Murals and community gardens.
pub mod social;
pub mod street;
/// [r12-yards] A household's things round its home: free ground, placing, meshes, picking.
pub mod yards;
pub mod surface;
/// [r5-layered] Bays under the raised roads: markets, hawkers, lock-ups, courts.
pub mod undercroft;
pub mod terrain;
pub mod toll;
pub mod textures;
pub mod vehicles;
pub mod vacant;
/// [r26-backlots] A neighbour's back plot drawn as its building grows.
pub mod back_grow;
/// [r11-lot-memory] Ghosts on walls, old slabs, painted-over signs.
pub mod lot_memory;
// [r12-grime] Grime and soft edges: how much, and the weathering channel.
pub mod weathering;
/// [r36-ground] Near-camera ground detail: grass clumps, flowers, leaf
/// litter, kerb weeds and garden clutter, from the drawn ground's sites.
pub mod ground_detail;

#[cfg(test)]
mod golden_tests;

pub use buildings::transit::{bus_stops, shelter_ground};
pub use buildings::dirty;
pub use toll::{toll_booths, TollDraw};
pub use buildings::rail::{box_number_mesh, container_geometry, freighter_cargo, real_box_geometry, yard_layout, YardLayout, YARD_RUNWAY_Y};
pub use buildings::BoxSlot;
pub use buildings::parts::{bay_row, is_stack_tier, BAY_LEN, BAY_TIER, BAY_W, PARK_TIER, QUAY_TIER};
pub use buildings::parts::{BoxLook, ShippingLine, SHIPPING_LINES, shipping_line, CONTAINER_20, CONTAINER_40, CONTAINER_W, CONTAINER_H};
pub use buildings::strip_mine_hole;
pub use buildings::{drawn_storeys, dome_rig_parts, SLIT_ARC, CraneLoad, TowerCrane, RoomLight, battery_lights, solar_head, solar_trackers, SolarTracker, SOLAR_HUB, SOLAR_MAX_TILT, building_style, style_extras, coal_vents, incinerator_vents, CoalVent, generate_building, wind_rotor, wind_turbines, BuildingRules, PlantField, CraneRig, crane_slew, GameRig, Extras, LandUseRules, Neighbour, Style, StyleBook, Turbine, NEON_MARK, NIGHT_MARK, WINDOW_LIGHT_MARK};
pub use mesh::MeshData;

/// [r16-tidy] How many boxes depot `b`'s yard layout holds: its style's
/// stacks (`Geometry::box_slots`, loading bays left out) as
/// `buildings::parts::stack_room` counts them, generated as the renderer
/// draws the building (default rules and palette; neighbours do not move
/// the stacks). `None` for a building that is not there.
pub fn yard_room(w: &nd_sim::World, b: nd_sim::BuildingId) -> Option<usize> {
    let g = depot_layout(w, b)?;
    let slots: Vec<BoxSlot> = g.box_slots.iter().copied().filter(|s| is_stack_tier(s.tier)).collect();
    Some(buildings::parts::stack_room(&slots))
}

/// [r19-port2] (Harvey F15) How many depot bays for its own parked fleet
/// depot `b`'s layout draws (slots of tier [`PARK_TIER`]), generated as
/// [`yard_room`] does.
pub fn yard_parks(w: &nd_sim::World, b: nd_sim::BuildingId) -> Option<usize> {
    let g = depot_layout(w, b)?;
    Some(g.box_slots.iter().filter(|s| s.tier == PARK_TIER).count())
}

/// Building `b` generated as [`yard_room`] and [`yard_parks`] read it.
fn depot_layout(w: &nd_sim::World, b: nd_sim::BuildingId) -> Option<Geometry> {
    let bld = w.buildings.get(b)?;
    let lot = w.footprint(b)?;
    let extras = style_extras(w, b, &[]);
    Some(generate_building(&lot, bld.land_use, bld.floors, bld.tier, bld.condition, bld.seed, &BuildingRules::default(), &Palette::default(), &extras))
}

/// [r16-tidy] Hand the sim what it needs from this crate: the yard layout
/// a depot's room comes from ([`yard_room`], `nd_sim::world::set_yard_layout`),
/// [r19-port2] and the depot bays it parks its fleet in ([`yard_parks`]).
/// The game calls it at start-up; so do probes that want the game's stock.
pub fn install_sim_hooks() {
    nd_sim::world::set_yard_layout(yard_room);
    nd_sim::world::set_park_layout(yard_parks);
}
pub use palette::Palette;
pub use surface::{Geometry, LeftBike, Lod, ParkedCar, Surface, WashLine};
pub use detail::DetailBand;
pub use terrain::{build_far_ground, build_terrain, flat_height, scatter_nature, terrain_height, TerrainConfig};
pub use textures::{anti_tiling, mip_chain, texture_set, GROUND_SETS};
pub use vacant::{generate_backland, generate_court, generate_vacant};
pub use vehicles::{vehicle_mesh, VehicleMesh};
