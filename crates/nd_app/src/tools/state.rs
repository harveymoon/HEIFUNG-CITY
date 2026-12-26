//! [`ToolState`]: the active tool and everything it is in the middle of.

use bevy::prelude::*;
use nd_sim::roads::RoadKind;
use nd_sim::{BuildingId, CitizenId, GestureId, LandUse, Vec2 as SVec2};

use super::{Depth, PaintStroke, Tool, TransitMode, ZoneMode, ELEVATION_MAX, ELEVATION_MIN, ELEVATION_STEP, POINT_PICK_RADIUS};
use crate::sim::Sim;

/// [r4-ramp] A point of the road being drawn as it was put.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PointClick {
    /// Where it was clicked.
    pub at: SVec2,
    /// The level it was put at (the Level dial's, or given).
    pub level: f32,
    /// It snapped onto a road (and took its height).
    pub snapped: bool,
}

#[derive(Resource)]
pub struct ToolState {
    pub tool: Tool,
    pub lanes_fwd: u8,
    pub lanes_bwd: u8,
    /// [r41-rail] Rail track laid as a single track (a quiet branch line,
    /// trains taking turns on it) instead of the default double track, one
    /// track each way.
    pub single_track: bool,
    /// [r37-app] (audit 26) What the Zone tool paints: a land use, a public
    /// beach, a nature park or a National Park (`set_zone` sets it).
    pub zone: ZoneTarget,
    pub points: Vec<SVec2>,
    pub status: String,
    /// Edit tool: what is being dragged.
    pub drag: Option<JointDrag>,
    pub hover_point: Option<(GestureId, usize)>,
    pub hover_gesture: Option<GestureId>,
    /// [free-placement] Bulldoze tool: the city building under the pointer
    /// (a click bulldozes it).
    pub hover_city_building: Option<nd_sim::BuildingId>,
    /// [pt-ux] Bulldoze tool: the piece of the hovered road a click takes
    /// (junction to junction), as metres along its built polyline.
    pub hover_piece: Option<(GestureId, f32, f32)>,
    /// [r25-roadfix] (A2) Bulldoze tool: a click takes the whole road it is
    /// on (the "Whole road" switch), not the piece between its junctions.
    pub bulldoze_whole: bool,
    /// [r25-roadfix] (A2) Bulldoze tool: the road a click found would go
    /// whole (no junction along it, or a road only planned): the next click
    /// on the same road confirms. Never one click for a whole road.
    pub bulldoze_confirm: Option<GestureId>,
    /// [r25-roadfix] (A2) Bulldoze tool: what a click on the hovered road
    /// takes, for the box beside the pointer: (whole road, title, lines).
    pub bulldoze_note: Option<(bool, String, Vec<String>)>,
    /// [r25-roadfix] Bulldoze tool: where the pointer (or the remote pin) is.
    pub bulldoze_at: Option<nd_sim::Vec2>,
    /// [r25-roadfix] Edit tool: the left button went down on the picked
    /// road's line away from its points (road, where): dragged further than
    /// `INSERT_DRAG`, a point is put into the road there and dragged.
    pub insert_press: Option<(GestureId, nd_sim::Vec2)>,
    /// [dirty-industry] Bulldoze tool: clean up contaminated ground
    /// instead of removing things, over a circle of `cleanup_radius` metres.
    pub cleanup: bool,
    pub cleanup_radius: f32,
    /// [free-placement] Buildings tool: what a click here would do and the
    /// site's outline. [r24-cursor] The one verdict: the cursor box, the
    /// plot wall and the Build panel's "Here:" line all read it.
    pub build_here: Option<BuildHere>,
    /// [r30-ringlots] (PT31-30) The Zone tool's land with no parcel near
    /// the pointer (`World::no_parcel_why_cached`), kept here as the
    /// screen's world is a new copy after every batch of ticks.
    pub zone_gaps: nd_sim::zoning::GapCache,
    /// [free-placement] The last site worked out, kept while the pointer
    /// stays on its parcel: (item, parcel, parcels version, lots, site).
    pub build_site: Option<(nd_sim::Placeable, usize, u64, usize, Result<nd_sim::PlacementSite, String>)>,
    /// [plant-scale] The verdict on that site (with a plant's figures),
    /// kept while nothing it depends on changes: (key, verdict).
    pub build_verdict: Option<(u64, BuildHere)>,
    /// Draw smooth roads through the clicked points.
    pub curved: bool,
    /// Road picked with the Edit tool for upgrading.
    pub selected_gesture: Option<GestureId>,
    /// Street or path.
    pub kind: RoadKind,
    /// [w1-roads] A street drawn for cars only (no pavements, highway speed,
    /// no lots along it): the Use dial. Never changed by the lanes.
    pub car_only: bool,
    /// [r34-offroad] The street's surface: paved, a gravel road or a dirt
    /// track (`nd_sim::roads::WaySurface`): the Surface dial.
    pub surface: nd_sim::roads::WaySurface,
    /// Buildings tool: the open sub-category, the item picked in it and
    /// the tier for services and attractions.
    pub build_cat: nd_sim::BuildCategory,
    pub build: nd_sim::Placeable,
    pub build_tier: nd_sim::Tier,
    /// Transit tool: drawing lines or placing a depot.
    pub transit_mode: TransitMode,
    /// The line being drawn or edited.
    pub route_sel: Option<nd_sim::RouteId>,
    pub hover_stop: Option<(nd_sim::RouteId, usize)>,
    /// [lines] The stop picked in the Lines window (or with the remote
    /// API's `bus select_stop`): marked on the map with a tall post.
    pub stop_sel: Option<(nd_sim::RouteId, usize)>,
    /// [lines] The bus line being edited (the Lines window's "Edit line"):
    /// map clicks add, insert, share, drag and remove its stops.
    pub line_edit: Option<super::line_edit::LineEdit>,
    /// [fix/buildings-ui] Shift held while editing a line (the map's
    /// preview of where a click would put the stop).
    pub line_shift: bool,
    /// [lines] The metro line opened in the Lines window.
    pub metro_sel: Option<nd_sim::subway::MetroLineId>,
    /// Where the right button went down (window pixels); a right *click*
    /// (released within a few pixels) finishes a gesture, a right drag only
    /// orbits the camera. None when it went down over the UI.
    pub right_press: Option<Vec2>,
    pub stop_drag: Option<(nd_sim::RouteId, usize)>,
    /// Draw the lines whatever tool is active.
    pub show_routes: bool,
    /// [subway] Metro mode: the stations of the line being laid, in order.
    /// [metro-ux] Clicked station by station; a loop when closed on the first.
    pub metro_draft: nd_sim::subway::MetroDraft,
    /// [metro-ux] The station under the pointer in Metro mode.
    pub metro_hover: Option<BuildingId>,
    /// [w1] The metro line being edited stop by stop (`metro_edit`).
    pub metro_edit: Option<super::metro_edit::MetroEdit>,
    /// [cable] The cable car line being drawn (`cable_ux`).
    pub cable: crate::cable_ux::CableDraft,
    /// Rail tool: station or freight yard.
    pub rail_kind: nd_sim::RailFacility,
    /// Rail tool: a dock instead of a station or yard.
    pub dock: Option<nd_sim::PortKind>,
    /// People starred in the person pane; listed in City Data, People, Favourites.
    pub favorites: Vec<CitizenId>,
    /// Zone tool: polygon, brush or marquee.
    pub zone_mode: ZoneMode,
    /// Zone brush radius in metres.
    pub brush_radius: f32,
    /// Zone tool: left button unzones instead of painting `land_use`.
    pub unzone: bool,
    pub stroke: Option<PaintStroke>,
    /// Parcel under the pointer (index into `World::parcels`).
    pub hover_parcel: Option<usize>,
    /// [grid-weather] Where the pointer meets the ground, for the Buildings
    /// tool's reading of the wind and sun under it.
    pub hover_ground: Option<SVec2>,
    /// A project being renamed in the toolbar: its id and the name so far.
    pub rename: Option<(u64, String)>,
    /// Zone tool, industrial land: the sub-zone painting sets (a key of
    /// `nd_sim::world::INDUSTRY_CHOICES`; "auto" lets the ground decide).
    pub industry: &'static str,
    /// [r4-leisure] Zone tool, commercial land: the sub-zone painting sets
    /// (a key of `nd_sim::commercial::COMMERCIAL_CHOICES`; "auto" lets the
    /// city decide; "leisure" paints leisure land, the old Entertainment).
    pub commercial: &'static str,
    /// Road tool: stamp roundabouts instead of drawing roads.
    pub roundabout: bool,
    /// [interchange] Road tool, Interchange preset: two clicks across the
    /// highway lay a diamond interchange (`World::plan_diamond`).
    pub interchange: bool,
    /// [r27-crossings] Road tool, Crosswalk: click a street to place a
    /// crosswalk (`crosswalk_kind`), drag one to move it, click one to
    /// take it away (`tools::crosswalk`).
    pub crosswalk: bool,
    /// What the Crosswalk tool places: a zebra (`None`), a push-button
    /// crossing or a footbridge.
    pub crosswalk_kind: nd_sim::junctions::CrossingUpgrade,
    /// A placed crosswalk pressed on, to move or take away on release.
    pub crosswalk_drag: Option<SVec2>,
    /// [w1-roads] The interchange's layout: the street under the highway
    /// or over it.
    pub interchange_layout: nd_sim::world::interchange::InterchangeLayout,
    /// [interchange] Why the diamond under the pointer would be refused, and
    /// where (refreshed with its hologram).
    pub interchange_refusal: Option<(String, SVec2)>,
    /// Roundabout radius (centre to the middle of the ring road), metres.
    pub ring_radius: f32,
    /// Roundabout ring lanes, 1 to 3 (`roads::RING_MAX_LANES`).
    pub ring_lanes: u8,
    /// Where the roundabout would go (snapped), while the pointer is on the map.
    pub ring_hover: Option<SVec2>,
    /// A centre set by the remote API (`tool {ring_at}`) that stands in
    /// for the pointer until the mouse is used.
    pub ring_pin: Option<SVec2>,
    /// Road tool: the level the next point is placed at, metres above the
    /// ground (Page Up / Page Down step it).
    pub elevation: f32,
    /// The level of each of `points` (kept in step by `push_point`).
    pub point_levels: Vec<f32>,
    /// [r4-ramp] Each of `points` as it was put: where it was clicked, the
    /// level it was put at (the Level dial's) and whether it snapped onto a
    /// road. The last point is the road's end for now and takes the height
    /// of a road it snaps to whatever the dial says; once another point
    /// follows it is put again from here as a point between (`click_road_point`).
    pub point_clicks: Vec<PointClick>,
    /// Road tool: drawing tunnels (deep, joined only to tunnels; portals
    /// where they climb to the ground).
    pub tunnel: bool,
    /// The layer the view shows and the tools work on.
    pub depth: Depth,
    /// What is wrong with the road being drawn (too steep, crossing at an
    /// awkward height), refreshed with its preview.
    pub grade_warnings: Vec<String>,
    /// [r42-bridges] The bridge picked for the road being drawn. The game
    /// never picks: the first point of the next road lets it go, whether
    /// this one was laid or given up (`push_resolved`).
    pub bridge: Option<nd_sim::bridges::BridgeKind>,
    /// What the road drawn costs and which bridges fit it (the hologram's
    /// last look at it).
    pub offer: Option<RoadOffer>,
    /// [r4-hillside] The points of the way up the slope offered (`hill`) for
    /// the road being drawn: the pane's button lays them instead.
    pub switchback: Option<Vec<SVec2>>,
    /// [r4-hillside] The pane's Zig-zag button was pressed.
    pub switchback_asked: bool,
    /// [r19-hills] The way up the hill offered (`World::hill_route`) for
    /// the steep legs of the road being drawn, with its numbers; or why
    /// none fits. `switchback` holds the points X lays.
    pub hill: Option<Result<nd_sim::HillRoute, String>>,
    /// [r19-hills] A tunnel through the hill offered instead
    /// (`World::hill_tunnel`): points and levels.
    pub hill_tunnel: Option<(Vec<SVec2>, Vec<f32>)>,
    /// [r19-hills] The pane's Tunnel button was pressed.
    pub hill_tunnel_asked: bool,
    /// [r19-hills] The road the way up is wanted for (points, levels, kind,
    /// lanes), waiting for the pointer to rest (`render::holo::sync_hill_offer`).
    pub hill_request: Option<HillRequest>,
    /// [r19-hillx] The way up (or tunnel) the pane's button put in place of
    /// the road drawn: laid as found.
    pub laid_route: Option<Vec<SVec2>>,
    /// [r19-hillx] The Topology aware draw method: legs too steep are laid
    /// along the way up the hill without X.
    pub topology: bool,
    /// [r19-hills] The Edit tool's picked point: its height is set on its
    /// own (Page Up / Page Down, the pane's buttons), a junction's with
    /// every road meeting there.
    pub edit_point: Option<SVec2>,
    /// A point set by the remote API (`tool {cursor}`) that stands in for
    /// the pointer in the road preview until the mouse moves.
    pub cursor_pin: Option<SVec2>,
    /// [districts] The District tool: the district painted, brush or
    /// polygon, the polygon's points (`crate::district_tool`).
    pub district: crate::district_tool::DistrictTool,
    /// [tools] The columns of the raised road being drawn, refreshed with
    /// its preview.
    pub pillars: PillarNote,
    /// [tools] The Intersection editor, when open.
    pub junction_editor: Option<crate::ui::junction::EditorState>,
    /// [pt-ux] Edit tool: the junction (or crosswalk) under the pointer,
    /// offered with an "Edit intersection" button (`ui::junction::hover_button`).
    pub junction_hover: Option<SVec2>,
    /// [fix/roads-tools] Edit tool: the junction under the pointer (every
    /// road meeting there moves with it).
    pub hover_joint: Option<nd_sim::Joint>,
    /// [fix/roads-tools] Road tool: draw a circle (centre, then radius).
    pub circle: bool,
    /// [tools] What implementing the active project would refuse on and
    /// [r25-keep] (PT30-13) do to the buildings that stand, and
    /// [r28-plancheck] the trial city implementing takes: the one check,
    /// run off the frame (`render::plan_check`).
    pub plan: crate::render::plan_check::PlanCheck,
    /// [r25-keep] The (project, plan version) whose demolitions the player
    /// was asked to confirm, and the one he confirmed.
    pub demolish_ask: Option<(u64, u64)>,
    pub demolish_ok: Option<(u64, u64)>,
    /// [r25-keep] The plan bar's list of buildings is open.
    pub impact_list: bool,
    /// [dams] (H1) Buildings tool, second step of a hydro plant: drawing
    /// its dam wall bank to bank.
    pub dam: Option<DamStep>,
    /// [dams] What the wall under the pointer would be: (ok, the read-out),
    /// refreshed every frame of the step.
    pub dam_note: Option<(bool, String)>,
}

/// [dams] (H1) The dam wall being drawn: for which plant, and the first
/// bank once clicked.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DamStep {
    pub plant: BuildingId,
    pub a: Option<SVec2>,
}

/// What the Edit tool is dragging: a junction with every road that meets there, a road's
/// own point or rounded corner, or a point just put into it.
#[derive(Clone, Debug)]
pub struct JointDrag {
    pub held: nd_sim::Held,
    /// Where it is now.
    pub at: SVec2,
    /// From the pointer to it: it does not jump to the pointer.
    off: SVec2,
    /// It has moved, and has its own step to undo.
    pub moved: bool,
    /// Where a road would turn too sharply with it where the pointer is.
    pub refused: Option<SVec2>,
}

impl JointDrag {
    /// `held`, at `at`, with the pointer at `pressed`.
    pub fn of(held: nd_sim::Held, at: SVec2, pressed: SVec2) -> Self {
        Self { held, at, off: at - pressed, moved: false, refused: None }
    }

    /// The pointer is at `p`. The first time it moves, a new step to undo is recorded; every
    /// later one amends that. (A press alone moves nothing.) Where a road would turn too
    /// sharply it stays where it was, and this says why.
    pub fn follow(&mut self, world: &mut nd_sim::World, p: SVec2) -> Result<(), String> {
        let to = p + self.off;
        if to.distance(self.at) < if self.moved { 0.01 } else { 0.5 } {
            self.refused = None;
            return Ok(());
        }
        match world.reshaped(self.held.moved(to)) {
            Ok(changes) => {
                world.set_gestures(changes, !self.moved);
                (self.at, self.moved, self.refused) = (to, true, None);
                Ok(())
            }
            Err(no) => {
                self.refused = Some(no.at);
                Err(no.why)
            }
        }
    }

    /// How many roads move with it.
    pub fn roads(&self) -> usize {
        self.held.roads.len()
    }
}

/// [r25-keep] (PT30-13) Before project `id` is implemented: would it pull
/// buildings down that the player has not confirmed yet? Then the count in
/// words (and the plan bar asks); None when nothing would, or he has said
/// yes for this very plan. `again_confirms`: asking a second time for the
/// same plan is the yes (Ctrl+Enter twice).
pub fn demolition_guard(core: &crate::sim_thread::SimCore, tools: &mut ToolState, id: u64, again_confirms: bool) -> Option<String> {
    let w: &nd_sim::World = core;
    let key = (id, w.plan_version);
    let active = w.project.as_ref().is_some_and(|p| p.id == id);
    let impact = if active {
        // [r28-plancheck] The plan view's check (waited for, never run twice).
        tools.plan.now(core).map(|(_, i)| i.clone())?
    } else {
        let p = w.parked_projects.iter().find(|p| p.id == id)?;
        w.plan_impact(&w.project_check(p))
    };
    let line = impact.lost_line()?;
    if tools.demolish_ok == Some(key) || (again_confirms && tools.demolish_ask == Some(key)) {
        return None;
    }
    tools.demolish_ask = Some(key);
    Some(format!("{line}. Nothing is built yet: press Demolish and build in the plan bar (or Ctrl+Enter again) to go ahead, or change the plan."))
}

/// [tools] What the player is told when implementing a project is refused:
/// nothing of it was built (it is all or nothing), and why.
pub fn refused_text(name: &str, roads: usize, why: &str) -> String {
    let why = why.trim_start_matches("Not implemented: ");
    if roads > 0 {
        format!("{name}: 0 of {roads} road{} built, nothing changed. {why}", if roads == 1 { "" } else { "s" })
    } else {
        format!("{name}: not implemented, nothing changed. {why}")
    }
}

/// [tools] What the Road tool says about the columns of the raised road
/// being drawn.
#[derive(Clone, Debug, Default)]
pub struct PillarNote {
    pub count: usize,
    /// Buildings a column would buy out (names).
    pub buyouts: Vec<String>,
    /// Empty lots a column takes.
    pub lots: usize,
    /// Why it cannot be built (no room for a column), if so.
    pub refusal: Option<String>,
    pub gaps: Vec<nd_sim::pillars::Gap>,
    pub at: Vec<SVec2>,
}

impl PillarNote {
    pub fn of(w: &nd_sim::World, plan: &nd_sim::pillars::PillarPlan) -> Self {
        Self {
            count: plan.pillars.len(),
            buyouts: plan.buyouts.iter().filter_map(|(_, b)| w.buildings.get(*b).map(|b| b.name.clone())).collect(),
            lots: plan.lots.len(),
            refusal: plan.refusal(),
            gaps: plan.gaps.clone(),
            at: plan.pillars.iter().map(|p| p.at).collect(),
        }
    }
}

/// Road presets in the spirit of Cities Skylines' road menu: (label, forward, backward, kind).
pub const ROAD_PRESETS: [(&str, u8, u8, RoadKind); 8] = [
    ("Path", 0, 0, RoadKind::Path),
    ("Rail", 0, 0, RoadKind::Rail),
    ("Lane", 1, 1, RoadKind::Street),
    ("Street", 2, 2, RoadKind::Street),
    ("Avenue", 3, 3, RoadKind::Street),
    ("One-way", 2, 0, RoadKind::Street),
    ("Ramp", 1, 0, RoadKind::Street),
    ("Highway", 4, 0, RoadKind::Street),
];

/// [w1-roads] The values a road preset (one of `ROAD_TYPES`) sets: kind,
/// lanes forward and back, cars only. Presets only set values; the Use,
/// lanes and level dials are independent of them.
pub fn preset_values(label: &str) -> Option<(RoadKind, u8, u8, bool)> {
    let l = label.to_ascii_lowercase();
    Some(match l.as_str() {
        "path" => (RoadKind::Path, 0, 0, false),
        "street" => (RoadKind::Street, 2, 2, false),
        "on-ramp" | "onramp" | "on_ramp" | "ramp" => (RoadKind::Street, 1, 0, true),
        "highway" => (RoadKind::Street, 4, 0, true),
        // Older names, kept for the remote API: a one-way street.
        "one-way" | "oneway" | "one_way" => (RoadKind::Street, 1, 0, false),
        _ => return None,
    })
}

/// [r34-offroad] The track road types (the Build window's and the remote
/// API's `road_type`): "Gravel road" (or "gravel") and "Dirt track" ("dirt").
pub fn track_type(label: &str) -> Option<nd_sim::roads::WaySurface> {
    nd_sim::roads::WaySurface::parse(label).filter(|s| s.is_track())
}

/// [w1-roads] The preset whose values these are exactly (any path is the
/// Path), "Rail" for track, or "Custom" when none matches: a preset button
/// lights only when the dials are just what it sets.
pub fn road_type_of(kind: RoadKind, lanes_fwd: u8, lanes_bwd: u8, car_only: bool) -> &'static str {
    match kind {
        RoadKind::Path => "Path",
        RoadKind::Rail => "Rail",
        RoadKind::Street => super::ROAD_TYPES.iter().copied().find(|t| preset_values(t) == Some((RoadKind::Street, lanes_fwd, lanes_bwd, car_only))).unwrap_or("Custom"),
    }
}

/// [w1-roads] The Use dial's value for these settings.
/// [r17-roundabouts] Ring lanes a new roundabout of `radius` gets unless
/// the player picks: two from 50 m across (a big ring carries the traffic
/// of big roads, and one lane round it queues), one below.
pub const RING_TWO_LANES_FROM: f32 = 25.0;

pub fn ring_lanes_for(radius: f32) -> u8 {
    if radius >= RING_TWO_LANES_FROM { 2 } else { 1 }
}

pub fn road_use_of(kind: RoadKind, car_only: bool) -> nd_sim::roads::RoadUse {
    match kind {
        RoadKind::Path => nd_sim::roads::RoadUse::Pedestrian,
        RoadKind::Street if car_only => nd_sim::roads::RoadUse::CarOnly,
        _ => nd_sim::roads::RoadUse::Mixed,
    }
}

/// [w1-roads] Settings switched to Use `u`: the lanes stay as they are (a
/// path becoming a street gets one lane each way, a car-only road two one
/// way only if it had none).
pub fn with_use(u: nd_sim::roads::RoadUse, kind: RoadKind, lanes_fwd: u8, lanes_bwd: u8) -> (RoadKind, u8, u8, bool) {
    use nd_sim::roads::RoadUse;
    let (f, b) = if kind == RoadKind::Street && lanes_fwd + lanes_bwd > 0 { (lanes_fwd, lanes_bwd) } else { (1, 1) };
    match u {
        RoadUse::Pedestrian => (RoadKind::Path, lanes_fwd, lanes_bwd, false),
        RoadUse::Mixed => (RoadKind::Street, f, b, false),
        RoadUse::CarOnly => (RoadKind::Street, f, b, true),
    }
}

/// [r42-bridges] A road being drawn, as the pane shows it: its price, its
/// crossings of the water with the bridges that fit, and why it would be
/// refused.
#[derive(Clone, Debug, Default)]
pub struct RoadOffer {
    pub cost: nd_sim::bridges::WorksCost,
    /// Meters of water it crosses, bridge by bridge.
    pub crossings: Vec<f32>,
    pub bridges: Vec<nd_sim::bridges::BridgeOffer>,
    /// A bridge must be picked before it is laid.
    pub wants_bridge: bool,
    pub refusal: Option<(String, Option<SVec2>)>,
}

impl RoadOffer {
    pub fn of(road: &Result<nd_sim::PlannedRoad, nd_sim::RoadRefusal>) -> RoadOffer {
        let (r, refusal, wants_bridge) = match road {
            Ok(r) => (r, None, false),
            Err(no) => (&no.road, Some((no.why.clone(), no.at)), no.wants_bridge),
        };
        RoadOffer { cost: r.cost, crossings: r.crossings.iter().map(|c| c.len).collect(), bridges: r.offers.clone(), wants_bridge, refusal }
    }
}

impl ToolState {
    /// What the Buildings tool puts down: the picked item at the picked tier.
    pub fn build_item(&self) -> nd_sim::Placeable {
        self.build.with_tier(self.build_tier)
    }

    /// Pick an item (and open its sub-category).
    pub fn pick_build(&mut self, p: nd_sim::Placeable) {
        self.build_cat = p.category();
        if let nd_sim::Placeable::Service(_, t) = p {
            self.build_tier = t;
        }
        self.build = p;
    }

    /// Where a point placed at `p` at `level` lands, and its level: it snaps
    /// onto a road only at about the same level (a viaduct passes over the
    /// street under it), unless `any` (an end, first or last: a ramp or a
    /// portal starts or ends on whatever road it is put on, at that road's
    /// height there, whatever the Level dial says, as the network lays it).
    /// [r4-ramp] Of the roads in reach, one at about `level` wins (a street
    /// under a viaduct for a point drawn at grade), then the nearest.
    pub fn road_snap_level(sim: &Sim, p: SVec2, kind: RoadKind, level: f32, any: bool) -> (SVec2, bool, f32) {
        // [park-paths] A path snaps onto a park's (or other grounds') gate
        // when one is nearer than any road; streets never do.
        if let Some(j) = Self::grounds_snap(sim, p, kind) {
            return (j, true, 0.0);
        }
        let roads = &sim.world.roads;
        // [fix/roads-tools] A path dropped by a street ends on its
        // pavement (G12), not on the street's centre or junction node.
        if kind == RoadKind::Path {
            if let Some((q, at)) = roads.dead_end_near(p, POINT_PICK_RADIUS).or_else(|| roads.pavement_snap(p, POINT_PICK_RADIUS)) {
                if any || (at - level).abs() < nd_sim::roads::GRADE_SEPARATION {
                    return (q, true, at);
                }
            }
        }
        match roads.snap_point_level(p, POINT_PICK_RADIUS, kind, level, any) {
            Some((q, at)) => (q, true, at),
            None => (p, false, level),
        }
    }

    /// [park-paths] The grounds gate a path point at `p` snaps onto: the
    /// nearest within the pick radius, unless a road is nearer.
    pub fn grounds_snap(sim: &Sim, p: SVec2, kind: RoadKind) -> Option<SVec2> {
        if kind != RoadKind::Path {
            return None;
        }
        let (q, on_road) = sim.world.roads.snap_point_kind(p, POINT_PICK_RADIUS, kind);
        let gate = sim.world.grounds_junction_near(p, POINT_PICK_RADIUS).map(|j| j.pos);
        // [parks] (D5) A park's hub gate: the path is laid to its edge
        // gate on that side when added, and the park walks it on.
        let hub = sim.world.park_hub_near(p, POINT_PICK_RADIUS).map(|h| h.1);
        let best = [gate, hub].into_iter().flatten().min_by(|a, b| a.distance(p).total_cmp(&b.distance(p)))?;
        (!on_road || q.distance(p) > best.distance(p)).then_some(best)
    }

    /// Add a point of the road being drawn with its level.
    pub fn push_point(&mut self, p: SVec2, level: f32) {
        self.push_resolved(PointClick { at: p, level, snapped: false }, p, level);
    }

    /// [AR1] Backspace: drop the last point, with its level and its click
    /// (the clicks fell out of step, so `draw_request` took every point as
    /// put and rounded a corner snapped onto a road: the junction was lost).
    pub fn pop_point(&mut self) {
        self.points.pop();
        let n = self.points.len();
        self.point_levels.truncate(n);
        self.point_clicks.truncate(n);
    }

    fn push_resolved(&mut self, click: PointClick, p: SVec2, level: f32) {
        self.sync_clicks();
        // [r42-bridges] Another road: its bridge is asked for again.
        if self.points.is_empty() {
            self.bridge = None;
        }
        self.points.push(p);
        self.point_levels.push(level);
        self.point_clicks.push(click);
    }

    /// `point_levels` and `point_clicks` one per point (the points are
    /// cleared and popped in many places; a point missing is taken as put).
    fn sync_clicks(&mut self) {
        let n = self.points.len();
        self.point_levels.resize(n, self.elevation);
        self.point_clicks.truncate(n);
        for i in self.point_clicks.len()..n {
            self.point_clicks.push(PointClick { at: self.points[i], level: self.point_levels[i], snapped: false });
        }
    }

    /// [r4-ramp] Click a point of the road being drawn at `p`, put at
    /// `level` where it lands on open ground. It is the road's end for now,
    /// so on a road it takes that road's height there whatever `level` is
    /// (a ramp from a viaduct down to a street); the point before it, no
    /// longer the end, is put again as a point between (it snaps only onto
    /// a road at about its own level: a road drawn under a viaduct passes
    /// under it). Where it lands, whether it snapped, its level.
    pub fn click_road_point(&mut self, sim: &Sim, p: SVec2, level: f32) -> (SVec2, bool, f32) {
        self.sync_clicks();
        let n = self.points.len();
        if n >= 2 {
            let c = self.point_clicks[n - 1];
            let (q, snapped, l) = Self::road_snap_level(sim, c.at, self.kind, c.level, false);
            self.points[n - 1] = q;
            self.point_levels[n - 1] = l;
            self.point_clicks[n - 1].snapped = snapped;
        }
        let (q, snapped, l) = Self::road_snap_level(sim, p, self.kind, level, true);
        self.push_resolved(PointClick { at: p, level, snapped }, q, l);
        (q, snapped, l)
    }

    /// [r4-ramp] The road being drawn with the pointer at `cursor` as its
    /// next point (the preview: hologram, grade warnings, columns): that
    /// point is the end, so it takes the height of a road it is on, and the
    /// last point clicked is then a point between.
    pub fn road_with_cursor(&self, sim: &Sim, cursor: Option<SVec2>) -> (Vec<SVec2>, Vec<f32>) {
        let mut pts = self.points.clone();
        let mut levels = self.levels();
        let Some(c) = cursor else { return (pts, levels) };
        let (c, _, l) = Self::road_snap_level(sim, c, self.kind, self.elevation, true);
        if pts.last().is_some_and(|p| p.distance(c) <= 0.5) {
            return (pts, levels);
        }
        let n = pts.len();
        if n >= 2 && self.point_clicks.len() == n {
            let k = self.point_clicks[n - 1];
            let (q, _, kl) = Self::road_snap_level(sim, k.at, self.kind, k.level, false);
            pts[n - 1] = q;
            levels[n - 1] = kl;
        }
        pts.push(c);
        levels.push(l);
        (pts, levels)
    }

    /// [r4-hillside] Put the offered zig-zag (`switchback`) in place of the
    /// road being drawn, every point on the ground. False when none is
    /// offered.
    pub fn take_switchback(&mut self) -> bool {
        let Some(z) = self.switchback.take() else { return false };
        if z.len() < 2 {
            return false;
        }
        self.points = z.clone();
        self.laid_route = Some(z.clone());
        self.point_levels = vec![0.0; z.len()];
        self.point_clicks = z.iter().map(|&p| PointClick { at: p, level: 0.0, snapped: false }).collect();
        true
    }

    /// [r19-hills] Look for the way up (and the tunnel) now, when the
    /// pointer has not rested long enough for `sync_hill_offer` to.
    pub fn ensure_hill_offer(&mut self, w: &nd_sim::World) {
        if self.hill.is_some() || self.switchback.is_some() {
            return;
        }
        if let Some(req) = self.hill_request.clone() {
            self.offer_hill(req.look(w));
        }
    }

    /// What the search for a way up the hill found, offered.
    pub fn offer_hill(&mut self, (way, tunnel): HillOffer) {
        self.switchback = way.as_ref().and_then(|h| h.as_ref().ok()).map(|r| r.points.clone());
        (self.hill, self.hill_tunnel) = (way, tunnel);
    }

    /// [r19-hills] Put the tunnel offered (`hill_tunnel`) in place of the
    /// road being drawn. False when none is offered.
    pub fn take_hill_tunnel(&mut self) -> bool {
        let Some((pts, levels)) = self.hill_tunnel.take() else { return false };
        if pts.len() < 2 {
            return false;
        }
        self.points = pts.clone();
        self.laid_route = Some(pts.clone());
        self.point_levels = levels.clone();
        self.point_clicks = pts.iter().zip(&levels).map(|(&p, &l)| PointClick { at: p, level: l, snapped: false }).collect();
        true
    }

    /// The levels of `points`, one each.
    pub fn levels(&self) -> Vec<f32> {
        let mut l = self.point_levels.clone();
        l.resize(self.points.len(), self.elevation);
        l
    }

    /// Pick a road preset by label (or "Tunnel"): its kind and lanes, and
    /// the depth it is built at; the view follows (tunnels underground,
    /// everything else on the ground).
    pub fn pick_preset(&mut self, label: &str) -> bool {
        // [r27-crossings] The Crosswalk tool: clicks on streets.
        if label.eq_ignore_ascii_case("crosswalk") {
            self.roundabout = false;
            self.interchange = false;
            self.crosswalk = true;
            self.crosswalk_drag = None;
            self.points.clear();
            self.point_levels.clear();
            if self.depth == Depth::Underground {
                self.depth = Depth::Ground;
            }
            return true;
        }
        if label.eq_ignore_ascii_case("interchange") {
            self.crosswalk = false;
            // [interchange] A diamond: the cross street is a two-way street
            // of the lanes set (a Street unless two-way lanes are set).
            self.roundabout = false;
            self.interchange = true;
            self.kind = RoadKind::Street;
            self.car_only = false;
            if self.lanes_fwd == 0 || self.lanes_bwd == 0 {
                self.lanes_fwd = 2;
                self.lanes_bwd = 2;
            }
            if self.tunnel {
                self.tunnel = false;
            }
            self.elevation = 0.0;
            self.points.clear();
            self.point_levels.clear();
            if self.depth == Depth::Underground {
                self.depth = Depth::Ground;
            }
            return true;
        }
        self.interchange = false;
        self.crosswalk = false;
        if label.eq_ignore_ascii_case("tunnel") {
            self.roundabout = false;
            self.kind = RoadKind::Street;
            if !self.tunnel && (self.lanes_fwd + self.lanes_bwd == 0 || self.kind != RoadKind::Street) {
                self.lanes_fwd = 2;
                self.lanes_bwd = 2;
            }
            self.tunnel = true;
            if self.elevation > nd_sim::roads::TUNNEL_LEVEL {
                self.elevation = nd_sim::roads::TUNNEL_DEPTH;
            }
            self.depth = Depth::Underground;
            return true;
        }
        let Some((name, f, b, k)) = ROAD_PRESETS.iter().find(|(l, ..)| l.eq_ignore_ascii_case(label)) else { return false };
        self.roundabout = false;
        self.kind = *k;
        if *k == RoadKind::Street {
            self.lanes_fwd = *f;
            self.lanes_bwd = *b;
        }
        // [w1-roads] The highway and its ramps are for cars only.
        self.car_only = matches!(*name, "Highway" | "Ramp");
        if self.tunnel {
            self.tunnel = false;
            self.elevation = 0.0;
        }
        if self.depth == Depth::Underground {
            self.depth = Depth::Ground;
        }
        true
    }

    /// [tools] Does the Road tool take the [ and ] keys (the camera zooms
    /// with them otherwise)?
    /// [fix/review-app] A different city starts (`city_reset`): drop
    /// everything that names the old city's ids (the drawing, drags,
    /// hovers, the route and stop being edited, favourites, the district
    /// polygon, the junction editor) and keep the player's choices: the
    /// tool, road kind and lanes, zone and brush, the Build pick, transit
    /// and rail modes, elevation, and the status line (the replacing
    /// command has just written it).
    pub fn forget_city(&mut self) {
        let fresh = ToolState {
            tool: self.tool,
            lanes_fwd: self.lanes_fwd,
            lanes_bwd: self.lanes_bwd,
            zone: self.zone,
            status: std::mem::take(&mut self.status),
            cleanup: self.cleanup,
            cleanup_radius: self.cleanup_radius,
            curved: self.curved,
            circle: self.circle,
            kind: self.kind,
            car_only: self.car_only,
            build_cat: self.build_cat,
            build: self.build,
            build_tier: self.build_tier,
            transit_mode: self.transit_mode,
            show_routes: self.show_routes,
            rail_kind: self.rail_kind,
            dock: self.dock,
            zone_mode: self.zone_mode,
            brush_radius: self.brush_radius,
            unzone: self.unzone,
            industry: self.industry,
            commercial: self.commercial,
            roundabout: self.roundabout,
            interchange: self.interchange,
            interchange_layout: self.interchange_layout,
            ring_radius: self.ring_radius,
            ring_lanes: self.ring_lanes,
            elevation: self.elevation,
            tunnel: self.tunnel,
            depth: self.depth,
            ..ToolState::default()
        };
        *self = fresh;
    }

    /// [fix/roads-tools] Draw straight, curved or a circle.
    pub fn set_draw(&mut self, m: super::DrawMethod) {
        if self.circle != (m == super::DrawMethod::Circle) {
            self.points.clear();
            self.point_levels.clear();
        }
        self.curved = m == super::DrawMethod::Curved;
        self.circle = m == super::DrawMethod::Circle;
        self.topology = m == super::DrawMethod::Topology;
    }

    /// [r41-rail] The lanes the way being drawn gets: a street's, a
    /// railway's tracks (one each way on a double-track line, none on a
    /// single track), none for a path.
    pub fn way_lanes(&self) -> (u8, u8) {
        match self.kind {
            RoadKind::Street => (self.lanes_fwd, self.lanes_bwd),
            RoadKind::Rail if !self.single_track => (1, 1),
            _ => (0, 0),
        }
    }

    /// [r30-roads] The road being drawn along `pts` at `levels` (the
    /// points clicked, perhaps with the pointer's), as a request for
    /// `World::plan_road`: the kind, lanes, use and draw method picked, the
    /// points snapped onto roads (kept, not rounded).
    pub fn draw_request(&self, pts: &[SVec2], levels: &[f32]) -> nd_sim::DrawRequest {
        let (lf, lb) = self.way_lanes();
        let mut r = nd_sim::DrawRequest::new(pts.to_vec(), levels.to_vec(), self.kind, lf, lb, self.car_only_flag());
        // The clicks name the points clicked; a point past them (the pointer) is an end.
        if self.point_clicks.len() == self.points.len() {
            r.snapped = (0..pts.len()).map(|i| self.point_clicks.get(i).is_some_and(|c| c.snapped)).collect();
        }
        r.curved = self.curved || self.circle;
        r.bridge = self.bridge;
        r
    }

    /// What the road being drawn is laid as.
    pub fn way_spec(&self) -> nd_sim::roads::WaySpec {
        let (f, b) = self.way_lanes();
        nd_sim::roads::WaySpec::new(self.kind, f, b, self.car_only_flag())
    }

    /// [r19-hillx] `pts` is (or starts with) the way up the button laid.
    pub fn is_laid_route(&self, pts: &[SVec2]) -> bool {
        self.laid_route.as_ref().is_some_and(|r| r.len() >= 2 && pts.len() >= r.len() && pts[..r.len()] == r[..] && self.points.len() >= r.len() && self.points[..r.len()] == r[..])
    }

    pub fn draw_method(&self) -> super::DrawMethod {
        if self.circle {
            super::DrawMethod::Circle
        } else if self.topology && !self.curved {
            super::DrawMethod::Topology
        } else if self.curved {
            super::DrawMethod::Curved
        } else {
            super::DrawMethod::Straight
        }
    }

    /// [fix/roads-tools] The road type being drawn (one of `ROAD_TYPES`):
    /// a two-way street, a one-way road too narrow for a highway (a ramp
    /// at one lane), or a highway (one-way, three lanes or more).
    pub fn road_type(&self) -> &'static str {
        // [r34-offroad] A gravel road or dirt track is its own type.
        if self.kind == RoadKind::Street && self.surface.is_track() {
            return self.surface.label();
        }
        road_type_of(self.kind, self.lanes_fwd, self.lanes_bwd, self.car_only)
    }

    /// [r34-offroad] The surface a street drawn now is laid with.
    pub fn surface_flag(&self) -> nd_sim::roads::WaySurface {
        if self.kind == RoadKind::Street && !self.car_only { self.surface } else { nd_sim::roads::WaySurface::Paved }
    }

    /// [r34-offroad] Set the Surface dial: a gravel road or dirt track is a
    /// two-way street of one lane each way for everyone (not cars only).
    pub fn set_surface(&mut self, s: nd_sim::roads::WaySurface) {
        self.surface = s;
        if s.is_track() {
            self.kind = RoadKind::Street;
            self.car_only = false;
            (self.lanes_fwd, self.lanes_bwd) = (1, 1);
            self.roundabout = false;
            self.interchange = false;
            self.crosswalk = false;
            self.tunnel = false;
        }
    }

    /// [w1-roads] The Use dial.
    /// [r17-roundabouts] Resize the roundabout to `radius`; its lanes
    /// follow the size (`ring_lanes_for`) unless the player picked others.
    pub fn set_ring_radius(&mut self, radius: f32) {
        let radius = radius.clamp(nd_sim::roads::RING_MIN_RADIUS, nd_sim::roads::RING_MAX_RADIUS);
        if self.ring_lanes == ring_lanes_for(self.ring_radius) {
            self.ring_lanes = ring_lanes_for(radius);
        }
        self.ring_radius = radius;
    }

    pub fn road_use(&self) -> nd_sim::roads::RoadUse {
        road_use_of(self.kind, self.car_only)
    }

    /// [w1-roads] Set the Use; the lanes stay.
    pub fn set_use(&mut self, u: nd_sim::roads::RoadUse) {
        if self.kind == RoadKind::Rail {
            return;
        }
        let (k, f, b, c) = with_use(u, self.kind, self.lanes_fwd, self.lanes_bwd);
        self.kind = k;
        if k == RoadKind::Street {
            (self.lanes_fwd, self.lanes_bwd) = (f, b);
        }
        self.car_only = c;
        self.roundabout = false;
        self.interchange = false;
        self.crosswalk = false;
        // [r34-offroad] A path or a road for cars only is never a track.
        if u != nd_sim::roads::RoadUse::Mixed {
            self.surface = nd_sim::roads::WaySurface::Paved;
        }
    }

    /// [w1-roads] The use stored on a road drawn now (`Gesture::Road`).
    pub fn car_only_flag(&self) -> Option<bool> {
        (self.kind == RoadKind::Street).then_some(self.car_only)
    }

    /// [fix/roads-tools] Pick a road type: its usual lanes, unless the
    /// lanes set already suit it. The level is kept (a tunnel is any road
    /// deep enough). False for a name that is no type.
    pub fn pick_type(&mut self, label: &str) -> bool {
        let ty = label;
        // [r34-offroad] "Gravel road" and "Dirt track" (the Build window's
        // and the remote API's road types) set the Surface dial.
        if let Some(sf) = track_type(ty) {
            self.set_surface(sf);
            return true;
        }
        if preset_values(ty).is_none() {
            return false;
        }
        self.surface = nd_sim::roads::WaySurface::Paved;
        self.roundabout = false;
        self.interchange = false;
        self.crosswalk = false;
        self.tunnel = false;
        let Some((k, f, b, c)) = preset_values(ty) else { return false };
        self.kind = k;
        if k == RoadKind::Street {
            (self.lanes_fwd, self.lanes_bwd) = (f, b);
        }
        self.car_only = c;
        true
    }

    /// [laptop-nav] Page Up / Page Down step the Road tool's level (not a
    /// roundabout's): no zoom on them then.
    pub fn captures_pages(&self) -> bool {
        // [r19-hills] The Edit tool's picked point too: its height.
        (self.tool == Tool::Road && !self.roundabout) || (self.tool == Tool::Edit && self.edit_point.is_some())
    }

    pub fn captures_brackets(&self) -> bool {
        // [w1-roads] A roundabout too: [ and ] raise and lower the ring.
        self.tool == Tool::Road
    }

    /// [tools] Raise or lower the whole road being drawn a step: every
    /// point placed so far and the next one.
    /// [r4-ramp] A point on a road stays at that road's height.
    pub fn step_whole_road(&mut self, up: bool) {
        let max = if self.tunnel { 0.0 } else { ELEVATION_MAX };
        let d = if up { ELEVATION_STEP } else { -ELEVATION_STEP };
        self.sync_clicks();
        for (l, c) in self.point_levels.iter_mut().zip(&mut self.point_clicks) {
            c.level = super::shift_level(c.level, d).clamp(ELEVATION_MIN, max);
            if !c.snapped {
                *l = super::shift_level(*l, d).clamp(ELEVATION_MIN, max);
            }
        }
        self.step_elevation(up);
    }

    /// Step the drawing level (tunnels stay deep).
    pub fn step_elevation(&mut self, up: bool) {
        let max = if self.tunnel { 0.0 } else { ELEVATION_MAX };
        // [sc-street] Past the levels that pass a way but do not clear it.
        let e = super::step_level(self.elevation, if up { ELEVATION_STEP } else { -ELEVATION_STEP });
        self.elevation = e.clamp(ELEVATION_MIN, max);
    }
}

impl Default for ToolState {
    fn default() -> Self {
        Self {
            district: Default::default(),
            tool: Tool::Inspect,
            lanes_fwd: 1,
            lanes_bwd: 1,
            single_track: false,
            zone: ZoneTarget::Use(LandUse::Residential),
            points: Vec::new(),
            status: String::new(),
            drag: None,
            right_press: None,
            hover_point: None,
            hover_gesture: None,
            hover_city_building: None,
            hover_piece: None,
            bulldoze_whole: false,
            bulldoze_confirm: None,
            bulldoze_note: None,
            bulldoze_at: None,
            insert_press: None,
            cleanup: false,
            cleanup_radius: 80.0,
            build_here: None,
            zone_gaps: Default::default(),
            build_site: None,
            build_verdict: None,
            car_only: false,
            surface: nd_sim::roads::WaySurface::Paved,
            curved: false,
            selected_gesture: None,
            kind: RoadKind::Street,
            build_cat: nd_sim::BuildCategory::Power,
            build: nd_sim::Placeable::Plant(nd_sim::PowerPlantKind::Solar),
            build_tier: nd_sim::Tier::Mid,
            transit_mode: TransitMode::Route,
            route_sel: None,
            hover_stop: None,
            stop_sel: None,
            line_edit: None,
            line_shift: false,
            metro_sel: None,
            stop_drag: None,
            show_routes: false,
            rail_kind: nd_sim::RailFacility::Station,
            metro_draft: Default::default(),
            cable: Default::default(),
            metro_hover: None,
            metro_edit: None,
            dock: None,
            favorites: Vec::new(),
            zone_mode: ZoneMode::Brush,
            brush_radius: 12.0,
            unzone: false,
            stroke: None,
            hover_parcel: None,
            hover_ground: None,
            rename: None,
            industry: "auto",
            commercial: "auto",
            roundabout: false,
            interchange: false,
            crosswalk: false,
            crosswalk_kind: nd_sim::junctions::CrossingUpgrade::None,
            crosswalk_drag: None,
            interchange_layout: Default::default(),
            interchange_refusal: None,
            ring_radius: 20.0,
            ring_lanes: 1,
            ring_hover: None,
            ring_pin: None,
            elevation: 0.0,
            point_levels: Vec::new(),
            point_clicks: Vec::new(),
            tunnel: false,
            depth: Depth::Ground,
            grade_warnings: Vec::new(),
            bridge: None,
            offer: None,
            switchback: None,
            switchback_asked: false,
            hill: None,
            hill_tunnel: None,
            hill_tunnel_asked: false,
            hill_request: None,
            laid_route: None,
            topology: false,
            edit_point: None,
            cursor_pin: None,
            pillars: Default::default(),
            junction_editor: None,
            junction_hover: None,
            hover_joint: None,
            circle: false,
            plan: Default::default(),
            demolish_ask: None,
            demolish_ok: None,
            impact_list: true,
            dam: None,
            dam_note: None,
        }
    }
}

impl ToolState {
    /// The roundabout the Road tool would stamp where the pointer is.
    pub fn ring_preview(&self) -> Option<nd_sim::roads::Ring> {
        if self.tool != Tool::Road || !self.roundabout {
            return None;
        }
        self.ring_hover.map(|c| nd_sim::roads::Ring::new(c, self.ring_radius, self.ring_lanes).at_level(self.elevation))
    }

    /// Does the mouse wheel belong to the tool (Ctrl+wheel sizes the
    /// roundabout) rather than the camera?
    pub fn captures_wheel(&self, ctrl: bool) -> bool {
        ctrl && self.tool == Tool::Road && self.roundabout
    }

    /// Does the active tool use right-drags itself (the District brush
    /// erases with them), so the camera must not orbit?
    pub fn captures_right_drag(&self) -> bool {
        // [fix/review-app] The District brush erases with a right-drag.
        // [r19-ui2] The Zone tool no longer does (Harvey 2026-11-26: it
        // took the orbit): it un-zones with Shift+drag instead.
        self.tool == Tool::District && self.district.mode == crate::district_tool::DistrictMode::Brush
    }

    /// [r19-ui2] Does the active tool use Shift+left drags itself (the
    /// zone brush and marquee un-zone with them), so the camera must not
    /// pan on Shift+drag?
    pub fn captures_shift_drag(&self) -> bool {
        self.tool == Tool::Zone && matches!(self.zone_mode, ZoneMode::Brush | ZoneMode::Marquee)
    }

    /// The land use a paint stroke gives: the selected one, or none when
    /// unzoning.
    pub fn paint_use(&self, erase: bool) -> Option<LandUse> {
        if erase || self.unzone { None } else { Some(self.land_use()) }
    }

    /// The industry sub-zone painting industrial land records.
    pub fn paint_industry(&self) -> Option<&'static str> {
        if self.unzone {
            return None;
        }
        match self.zone {
            ZoneTarget::Use(LandUse::Industrial) => Some(self.industry),
            // [r4-leisure] commercial land's sub-zone (leisure included)
            ZoneTarget::Use(LandUse::Commercial | LandUse::Entertainment) => Some(self.commercial),
            z => z.park_sub_zone(),
        }
    }

    /// The land use the Zone tool paints (a park for the park kinds).
    pub fn land_use(&self) -> LandUse {
        self.zone.land_use()
    }

    /// [r37-app] (audit 26) Pick what the Zone tool paints, painting (not
    /// unzoning) from now: the one setter the Build window, the remote
    /// `tool` and its `land_use` share. [r4-leisure] Leisure (the old
    /// Entertainment) is Commercial with the leisure sub-zone.
    pub fn set_zone(&mut self, z: ZoneTarget) {
        self.unzone = false;
        self.zone = match z {
            ZoneTarget::Use(LandUse::Entertainment) => {
                self.commercial = "leisure";
                ZoneTarget::Use(LandUse::Commercial)
            }
            z => z,
        };
    }

    /// [r4-leisure] Set the commercial sub-zone by key ("auto", "offices",
    /// "entertainment" for leisure, ...).
    pub fn set_commercial(&mut self, key: &str) -> Result<(), String> {
        use nd_sim::commercial::{CommercialSub, COMMERCIAL_CHOICES};
        if !CommercialSub::is_choice(key) {
            return Err(format!("unknown commercial sub-zone {key:?}; one of {}", COMMERCIAL_CHOICES.map(|c| c.0).join(", ")));
        }
        self.commercial = CommercialSub::from_key(key).map_or("auto", |s| s.key());
        Ok(())
    }

    /// [waterfront] Painting public beaches.
    pub fn painting_beach(&self) -> bool {
        self.zone == ZoneTarget::Beach && !self.unzone
    }
}

/// [r37-app] (audit 26) What the Zone tool paints: the one encoding the
/// tool, the Build window's items and the remote API (`tool`, `paint`)
/// share, with its names. A park kind paints park land with its sub-zone.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ZoneTarget {
    Use(LandUse),
    /// [waterfront] Public beaches: parks on parcels that run down to the water.
    Beach,
    /// [r19-nature] Nature parks: the ground left as it lies (trails, woodland, a viewpoint).
    NaturePark,
    /// [r34-wild] A National Park: a nature park that is protected land.
    NationalPark,
}

impl ZoneTarget {
    /// A name the API takes: a land use (`LandUse::parse`, "leisure"
    /// included), "beach", "nature" or "national_park" and their spellings.
    pub fn parse(s: &str) -> Option<ZoneTarget> {
        match s.trim().to_ascii_lowercase().replace([' ', '-'], "_").as_str() {
            "beach" | "public_beach" => Some(ZoneTarget::Beach),
            "nature" | "nature_park" | "naturepark" => Some(ZoneTarget::NaturePark),
            "national" | "national_park" | "nationalpark" => Some(ZoneTarget::NationalPark),
            other => LandUse::parse(other).map(ZoneTarget::Use),
        }
    }

    /// The name replies report it under (parsed back by `parse`).
    pub fn key(self) -> &'static str {
        match self {
            ZoneTarget::Use(lu) => lu.label(),
            ZoneTarget::Beach => "beach",
            ZoneTarget::NaturePark => "nature_park",
            ZoneTarget::NationalPark => "national_park",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            ZoneTarget::Use(lu) => lu.label(),
            ZoneTarget::Beach => "Public beach",
            ZoneTarget::NaturePark => "Nature park",
            ZoneTarget::NationalPark => "National Park",
        }
    }

    pub fn land_use(self) -> LandUse {
        match self {
            ZoneTarget::Use(lu) => lu,
            _ => LandUse::Park,
        }
    }

    /// The sub-zone a park kind paints with.
    pub fn park_sub_zone(self) -> Option<&'static str> {
        match self {
            ZoneTarget::Use(_) => None,
            ZoneTarget::Beach => Some(nd_sim::shore::BEACH_SUBZONE),
            ZoneTarget::NaturePark => Some(nd_sim::nature_park::NATURE_SUBZONE),
            ZoneTarget::NationalPark => Some(nd_sim::wild::NATIONAL_SUBZONE),
        }
    }
}

#[cfg(test)]
mod zone_target_tests {
    use super::*;

    /// [r37-app] (audit 26) Every target's key parses back to it, and a
    /// target picked after an unzone paints (it used to keep erasing).
    #[test]
    fn zone_targets_round_trip_and_end_unzoning() {
        let mut all: Vec<ZoneTarget> = vec![ZoneTarget::Beach, ZoneTarget::NaturePark, ZoneTarget::NationalPark];
        all.extend([LandUse::Residential, LandUse::Commercial, LandUse::Industrial, LandUse::Park].map(ZoneTarget::Use));
        for z in all {
            assert_eq!(ZoneTarget::parse(z.key()), Some(z), "{}", z.key());
        }
        assert_eq!(ZoneTarget::parse("public beach"), Some(ZoneTarget::Beach));
        assert_eq!(ZoneTarget::parse("National Park"), Some(ZoneTarget::NationalPark));
        let mut t = ToolState::default();
        t.unzone = true;
        t.set_zone(ZoneTarget::Beach);
        assert!(!t.unzone && t.painting_beach() && t.land_use() == LandUse::Park);
        assert_eq!(t.paint_industry(), Some(nd_sim::shore::BEACH_SUBZONE));
        t.set_zone(ZoneTarget::Use(LandUse::Entertainment));
        assert_eq!((t.land_use(), t.commercial), (LandUse::Commercial, "leisure"));
    }
}

#[cfg(test)]
mod road_use_tests {
    use super::*;
    use nd_sim::roads::RoadUse;

    /// [w1-roads] A preset lights only when the dials are exactly its
    /// values; the lanes never change the Use.
    #[test]
    fn presets_light_only_on_their_exact_values_and_lanes_keep_the_use() {
        let mut t = ToolState::default();
        assert!(t.pick_type("Street"));
        assert_eq!((t.kind, t.lanes_fwd, t.lanes_bwd, t.car_only), (RoadKind::Street, 2, 2, false));
        assert_eq!(t.road_type(), "Street");
        // Three lanes one way: custom, still Mixed.
        (t.lanes_fwd, t.lanes_bwd) = (3, 0);
        assert_eq!(t.road_type(), "Custom");
        assert_eq!(t.road_use(), RoadUse::Mixed);
        assert_eq!(t.car_only_flag(), Some(false), "stored on the road as Mixed");
        // Car-only: the lanes stay.
        t.set_use(RoadUse::CarOnly);
        assert_eq!((t.lanes_fwd, t.lanes_bwd), (3, 0));
        assert_eq!(t.road_type(), "Custom");
        (t.lanes_fwd, t.lanes_bwd) = (4, 0);
        assert_eq!(t.road_type(), "Highway");
        assert!(t.pick_type("On-ramp"));
        assert_eq!((t.lanes_fwd, t.lanes_bwd, t.car_only), (1, 0, true));
        assert_eq!(t.road_type(), "On-ramp");
        t.set_use(RoadUse::Mixed);
        assert_eq!(t.road_type(), "Custom", "a mixed one-lane one-way is no preset");
        t.set_use(RoadUse::Pedestrian);
        assert_eq!((t.kind, t.road_type()), (RoadKind::Path, "Path"));
        assert_eq!(t.car_only_flag(), None);
        assert_eq!(road_type_of(RoadKind::Street, 2, 2, true), "Custom");
    }

    /// [AR1] Backspace keeps the clicks in step with the points, so a
    /// corner snapped onto a road stays put (is not rounded off it).
    #[test]
    fn backspace_keeps_a_snapped_corner_unrounded() {
        let mut t = ToolState::default();
        assert!(t.pick_type("Street"));
        t.push_point(SVec2::new(0.0, 0.0), 0.0);
        t.push_point(SVec2::new(100.0, 0.0), 0.0);
        t.point_clicks[1].snapped = true;
        t.push_point(SVec2::new(100.0, 100.0), 0.0);
        t.push_point(SVec2::new(200.0, 100.0), 0.0);
        t.pop_point();
        assert_eq!((t.points.len(), t.point_levels.len(), t.point_clicks.len()), (3, 3, 3));
        let r = t.draw_request(&t.points.clone(), &t.point_levels.clone());
        assert_eq!(r.snapped, vec![false, true, false], "the snapped corner is kept (not rounded off it)");
    }
}

/// [r19-hills] What a way up the hill is wanted for: the road drawn so far
/// (the points clicked, or the first and the pointer), its kind and lanes.
#[derive(Clone, Debug, PartialEq)]
pub struct HillRequest {
    pub points: Vec<SVec2>,
    pub levels: Vec<f32>,
    pub kind: nd_sim::roads::RoadKind,
    pub lanes_fwd: u8,
    pub lanes_bwd: u8,
    /// The road's use (`Segment::car_only`).
    pub car_only: Option<bool>,
}

/// The way up found for it (none where no leg is too steep), and a tunnel through.
pub type HillOffer = (Option<Result<nd_sim::HillRoute, String>>, Option<(Vec<SVec2>, Vec<f32>)>);

impl HillRequest {
    /// Look for both: a few milliseconds, up to a few tenths of a second on a big steep hill.
    pub fn look(&self, w: &nd_sim::World) -> HillOffer {
        let straight = self.points.len() == 2 && self.levels.iter().all(|l| *l == 0.0);
        (w.hill_route_along(&self.points, &self.levels, self.spec()), if straight { w.hill_tunnel(self.points[0], self.points[1], self.spec()) } else { None })
    }

    /// What the road is drawn as.
    pub fn spec(&self) -> nd_sim::roads::WaySpec {
        nd_sim::roads::WaySpec::new(self.kind, self.lanes_fwd, self.lanes_bwd, self.car_only)
    }

    /// [r19-hillx] The same road up to a small move of the pointer: the
    /// offer is kept (and its rest timer runs on) while the mouse drifts a
    /// few metres, instead of being thrown away every frame.
    pub fn near(&self, o: &HillRequest) -> bool {
        if self.spec() != o.spec() || self.points.len() != o.points.len() || self.levels != o.levels {
            return false;
        }
        let span = self.points.first().zip(self.points.last()).map_or(0.0, |(a, b)| a.distance(*b));
        let tol = (span * 0.03).clamp(3.0, 12.0);
        self.points.iter().zip(&o.points).all(|(a, b)| a.distance(*b) <= tol)
    }
}

/// [r24-cursor] The Buildings tool's verdict under the pointer: whether a
/// click would build, a title, the details (cost with earthworks, upkeep,
/// the real site area, a plant's MW and the park it joins; or why not)
/// and the site's outline. Worked out once a frame (`tools::buildings`).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct BuildHere {
    pub ok: bool,
    pub title: String,
    pub lines: Vec<crate::ui::cursor_info::Line>,
    pub outline: Vec<SVec2>,
}

impl BuildHere {
    /// A refusal: `why` under the item's name.
    pub fn refused(what: nd_sim::Placeable, why: String) -> Self {
        BuildHere { ok: false, title: format!("Can't build {} here", what.label()), lines: vec![crate::ui::cursor_info::Line::bad(why)], outline: Vec::new() }
    }

    /// The details in a line each (the Build panel's "Here:" line).
    pub fn note(&self) -> String {
        self.lines.iter().map(|l| l.text.as_str()).collect::<Vec<_>>().join("
")
    }

    /// As the box beside the pointer: a refusal, or the offer with "click to build".
    pub fn info(&self) -> crate::ui::cursor_info::CursorInfo {
        use crate::ui::cursor_info::{CursorInfo, Line, Priority};
        let mut lines = self.lines.clone();
        if self.ok {
            lines.push(Line::good("click to build"));
        }
        CursorInfo::new("build", if self.ok { Priority::Offer } else { Priority::Refusal }, self.title.clone(), lines)
    }
}
