//! The pedestrian network: pavements on both sides of every street, path
//! centres, crossings, a walkable setback loop around every usable lot, an
//! alley cross inside the Stacks, and gates between lots that share an
//! edge. Walkers route over this with A*, so people cut through blocks and
//! the shops they pass get walk-in trade.
//!
//! Streets are crossed only at crossings (`Crossing`): a crosswalk across
//! every arm of a junction of three or more streets, set back where
//! `nd_procgen::street` paints its zebra (signalised with the junction, see
//! `traffic/crosswalk.rs`); a zebra where a footpath meets a street and
//! where the player painted one ([r27-crossings] `placed_crossings`: no
//! automatic mid-block zebras any more); and the end
//! of a dead end, unmarked. Pavements meet round the corners of a junction,
//! never through its middle. Opposite lot fronts are also joined by `Jay`
//! edges, which only jaywalkers' routes may use (`route_with`).

use crate::geom::{self, Grid};
use crate::roads::{NodeId, RoadKind, RoadNetwork, SegmentId};
use crate::zoning::{Lot, LotId, SIDEWALK};
use crate::{LandUse, LandValue, Tier};
use glam::Vec2;
use slotmap::SlotMap;
use std::collections::{BinaryHeap, HashMap};

mod build;
mod decks;
mod floors;
mod footbridge;
mod grounds;
mod route;
mod setbacks;

pub use build::*;
pub use decks::DeckPlan;
pub(crate) use route::verify_routes;
pub use route::{Manner, WaysFrom, USUAL_DETOUR};
pub use floors::*;
pub use footbridge::*;
pub use grounds::*;
pub use setbacks::*;

/// Inset of the walkable loop from the parcel edge.
const LOOP_INSET: f32 = 1.2;
/// Longest shared boundary needed before two lots get a gate.
const GATE_MIN_SHARED: f32 = 4.0;
/// How far a lot's front node may be from the pavement to connect.
const FRONT_REACH: f32 = 14.0;
/// [pt-walk] How far a landlocked lot with no other way out reaches for
/// the pavement.
const LANDLOCKED_REACH: f32 = 90.0;
/// Cell size of the node index; pavement nodes are a lot's width apart.
const NODE_CELL: f32 = 20.0;
/// Route cost multipliers. Park paths are pleasant, so routes prefer them
/// a little; interior edges (alleys, loops, gates) cost a little more so
/// people do not thread through back yards when the pavement is as short.
const PARK_FACTOR: f32 = 0.92;
const INTERIOR_FACTOR: f32 = 1.15;
/// Middle of a junction's zebras beyond its widest half width: the node
/// radius (widest half width + 1) plus 2.3 m, where `nd_procgen::street`
/// paints them.
pub const CROSSWALK_BACK: f32 = 3.3;
/// A roundabout arm's zebra is further out, past the splitter island.
/// [r17-roundabouts] Two car lengths out from where the arm's lanes begin
/// (was 7.5 m, one short car): a car leaving the ring that stops for
/// walkers, and the one behind it, stand on the arm, not across the ring
/// (Harvey's east-road rings queued behind cars held at their exits'
/// zebras). The middle of the zebra is this far beyond the widest half
/// width at the ring node; its near edge about 10 m beyond the node's
/// radius.
pub const RING_CROSSWALK_BACK: f32 = 13.0;
/// Half the depth of a zebra along the street.
pub const CROSSWALK_HALF: f32 = 1.2;
/// The longest straight a junction corner's rounded kerb takes along each
/// arm (`nd_procgen::street`): the nose of a sharp fork is rounded tightly
/// rather than over tens of metres.
pub const CORNER_TANGENT_MAX: f32 = 4.0;
/// [r46-fix] How far the way around a corner may cut over what is beside the
/// sidewalks' paving, m (`WalkGraph::sidewalk_corner`).
const OFF_PAVING: f32 = 0.3;

/// How far from the curb people walk along a street, m: the middle of the sidewalk, and a bit.
const BESIDE_CURB: f32 = SIDEWALK * 0.55;

/// [r47-cross] How far past the edge of its widest street a junction reaches, m: there the curbs
/// begin to go around its corners (`LaneNetwork::node_radius`, and 0.6 in `nd_procgen::street`).
const JUNCTION_EDGE: f32 = 1.6;
/// [r27-crossings] An older save's runs of street longer than this had
/// automatic mid-block zebras, about one every `MIDBLOCK_EVERY` metres
/// (`legacy_midblock_crossings`, used only to take them away).
pub const MIDBLOCK_MIN: f32 = 170.0;
pub const MIDBLOCK_EVERY: f32 = 120.0;
/// Jaywalking edges join lot fronts across a street at most this far apart
/// along it, and cost this many metres extra (the look and the dash).
const JAY_REACH: f32 = 12.0;
const JAY_PENALTY: f32 = 4.0;
/// [tools] What crossing at grade under a footbridge costs a walker over
/// its length, in metres: the wait for a gap or the light. Walkers take the
/// bridge when its stairs cost no more than this extra (`route_nodes_with`).
pub const BRIDGED_GRADE_PENALTY: f32 = 30.0;
/// `WalkEdge::cross` of an edge that crosses no street.
pub const NO_CROSSING: u32 = u32::MAX;
/// [walk-crossings] Jaywalking edges within this far of a footbridge (its
/// crossing's middle), over a street running the same way, are taken out:
/// next to a bridge nobody plans to dash across the traffic.
pub const JAY_BRIDGE_SHADOW: f32 = 80.0;
/// [walk-crossings] The same round a crosswalk the player removed.
pub const JAY_REMOVED_SHADOW: f32 = 30.0;
/// [walk-crossings] A footbridge also replaces the other crosswalks over
/// its street (same way, middles this close), unless the player set them
/// up themselves: walkers there go over the bridge.
pub const FOOTBRIDGE_REPLACES: f32 = 30.0;
/// [walk-crossings] What an unmarked crossing of a roundabout's own lanes
/// (out to its island) costs a route over its length, metres: the walk
/// goes round the outside, crossing the arms at their crosswalks, unless
/// the island is where it is going.
pub const RING_CROSS_PENALTY: f32 = 60.0;
/// [r1-roads] (K15) A footpath meeting a street within this far of a
/// crosswalk (a junction's or another zebra, middle to middle) gets no zebra
/// of its own (`close_redundant_path_zebras`).
pub const PATH_ZEBRA_NEAR: f32 = 20.0;
/// [r4-crossings] Two crosswalks of neighbouring junctions over the same
/// street closer than this (middle to middle): only the first is kept.
pub const CROSSING_MIN_GAP: f32 = 8.0;
/// [r4-crossings] An at-grade crossing over a street this close to a
/// footbridge or an underpass over (or under) the same street, middle to
/// middle, costs a route `BRIDGED_GRADE_PENALTY` more: walkers go a short
/// way round to cross off the road (Harvey: "walkers should prioritize an
/// overpass nearby instead of a crosswalk if they can").
pub const BRIDGE_DRAW: f32 = 50.0;
/// [r1-roads] (K48) A dead-end street this short (junction to its end, in
/// one piece) has no crosswalk over its mouth: the pavement round its end
/// is a few steps further (`close_redundant_path_zebras`).
pub const DEAD_END_STUB: f32 = 30.0;
/// [r10-walk-kerb] A footpath end with no street at its road node, this
/// close to the middle of a street's pavement (on it, at its kerb, or a
/// step off its back), is joined to that pavement (`join_kerb_ends`).
pub const KERB_JOIN_REACH: f32 = SIDEWALK;
/// [r10-walk-kerb] It joins a pavement node this close to where it meets
/// the pavement (a lot front, a zebra's end) instead of adding one there.
const KERB_NODE_SNAP: f32 = 2.5;

/// [park-paths] Gates on the edges of a lot `outline` for paths to be drawn
/// to: one every 40 m or so on each edge of 10 m or more (up to three),
/// `GATE_OUT` outside it, except on the edges in `skip` (shared with more
/// of the same park).
pub fn edge_gates(outline: &[Vec2], skip: &[usize]) -> Vec<Vec2> {
    let n = outline.len();
    let mut out = Vec::new();
    if n < 3 {
        return out;
    }
    for i in 0..n {
        if skip.contains(&i) {
            continue;
        }
        let (a, b) = (outline[i], outline[(i + 1) % n]);
        let len = a.distance(b);
        if len < 10.0 {
            continue;
        }
        let d = (b - a) / len;
        let k = ((len / 40.0).ceil() as usize).clamp(1, 3);
        for j in 0..k {
            let m = a + d * (len * (j as f32 + 0.5) / k as f32);
            let normal = Vec2::new(d.y, -d.x);
            let q = if geom::point_in_polygon(m + normal * 0.2, outline) { m - normal * GATE_OUT } else { m + normal * GATE_OUT };
            if !geom::point_in_polygon(q, outline) {
                out.push(q);
            }
        }
    }
    out
}

#[derive(Clone, Debug)]
pub struct WalkNode {
    pub pos: Vec2,
    /// Lot this node lies inside, for lot-interior edges.
    pub lot: Option<LotId>,
    /// Lots whose frontage this node passes, for footfall.
    pub near: Vec<LotId>,
    /// [tools] Height above the ground, metres: 0 at grade, the walkway's
    /// height on a raised walkway (a footbridge, later a skywalk).
    pub level: f32,
    /// [r4-metroloop] A pavement up on a deck: laid along a viaduct or a
    /// raised bridge where the way stands `VIADUCT_LEVEL` or more above
    /// the ground. Still at `level` 0 (the way's own height says how high,
    /// `World::way_height_on_leg`), but a walk that starts or ends on the
    /// ground is not snapped onto it (`WalkGraph::snap_end`).
    pub deck: bool,
    /// [r4-metroloop] Laid along a way off the ground (a deck, a bridge, an
    /// embankment or cutting: what `World::way_height_on_leg` lifts a
    /// walker onto). A leg between nodes that are not is at grade.
    pub lifted: bool,
    /// [r39-people] The way it is laid along (a sidewalk's street, a path;
    /// a corner's is one of its junction's) and how far along it: what it
    /// stands on when that is not the ground (`World::node_base`). None for
    /// a lot's own walks and in a tunnel.
    pub on: Option<(SegmentId, f32)>,
    /// [r45-crowd] On a street's sidewalk: which side of that street, from its
    /// `a` end to its `b` end.
    pub side: Option<Hand>,
}

/// [r45-crowd] A side of the street, for whoever walks along it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Hand {
    Right,
    Left,
}

impl Hand {
    fn other(self) -> Self {
        match self {
            Hand::Right => Hand::Left,
            Hand::Left => Hand::Right,
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct WalkEdge {
    pub to: u32,
    pub len: f32,
    /// Inside a lot (alley, setback, gate) rather than on a public street.
    pub interior: bool,
    /// A park path: pleasant, so routes prefer it a little.
    pub park: bool,
    /// Index into `WalkGraph::crossings` when the edge crosses a street.
    pub cross: u32,
    /// [tools] Part of a raised walkway (its deck or its stairs): off the
    /// street, so nobody on it holds up traffic. Footbridges are the first;
    /// skywalks between buildings can join them (`WalkGraph::raised`).
    pub raised: bool,
    /// [under-construction] A player path's join onto public grounds
    /// (`add_grounds`): shut, like a park's walkways, while the grounds'
    /// building is still a site (`WalkGraph::closed`).
    pub gate: bool,
}

/// What kind of place a walker crosses a street.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CrossingKind {
    /// Across an arm of a junction of three or more streets: signalised
    /// when the junction is, a zebra otherwise.
    Junction,
    /// A painted zebra: a footpath over a street, or mid-block.
    Zebra,
    /// Unmarked but fair: the end of a dead end, a roundabout's own lanes.
    Informal,
    /// Straight over between opposite lot fronts: jaywalking.
    Jay,
}

/// One place a walker crosses a street: the edge between nodes `a` and `b`.
#[derive(Clone, Debug)]
pub struct Crossing {
    pub a: u32,
    pub b: u32,
    /// The street crossed.
    pub segment: SegmentId,
    /// The junction it belongs to, for a junction's crosswalk.
    pub node: Option<NodeId>,
    /// [r47-cross] That junction's own piece of the street: `segment` itself but where the
    /// street comes in on a curve and the crosswalk lies on a piece farther out
    /// (`crosswalk_place`).
    pub arm: SegmentId,
    pub kind: CrossingKind,
    /// Its middle, on the street's centre line.
    pub mid: Vec2,
    /// [tools] A push-button signal: drivers get a red only after a walker
    /// presses the button (`traffic::crosswalk`, `world/pedestrians.rs`).
    pub button: bool,
    /// [tools] A footbridge spans it: walkers prefer the bridge.
    pub bridged: bool,
    /// [footbridge] The footbridge over it replaced it: the at-grade edge
    /// is gone from the walk graph, nothing is painted, no walk light, and
    /// drivers do not give way here (someone still out on it, on a route
    /// planned before, is watched like anyone in the road). [walk-crossings]
    /// Also a crosswalk the player removed, one a nearby footbridge
    /// replaced and a jaywalk in a footbridge's shadow.
    pub closed: bool,
    /// [walk-crossings] Over the mouth of a highway's slip road: walkers
    /// may use it only as a proper crossing, with the junction's walk
    /// lights (`shut` otherwise), a push button, or a footbridge.
    pub ramp: bool,
    /// [walk-crossings] Not open to walkers now (a slip road's mouth at a
    /// junction without signals): routes leave it out. Kept up to date by
    /// `World::refresh_crossings`, as junction signals change.
    pub shut: bool,
    /// [walk-crossings] Across a roundabout's own lanes, out to its island.
    pub ring: bool,
    /// [walk-crossings] Lanes of the street crossed, both ways together.
    pub lanes: u8,
    /// [r4-crossings] A footbridge or an underpass crosses the same street
    /// close by (`BRIDGE_DRAW`): walkers prefer it (`route_cost`).
    pub near_bridge: bool,
}

impl Crossing {
    /// Somewhere anyone may cross (minding the lights, if any).
    pub fn lawful(&self) -> bool {
        self.kind != CrossingKind::Jay
    }

    /// Painted on the road (a junction's crosswalk or a zebra): drivers give
    /// way to people on it. Elsewhere (a dead end, a roundabout's own lanes,
    /// straight over mid-block) nothing is painted and nobody stops: the
    /// walker finds a gap, at their own risk.
    pub fn marked(&self) -> bool {
        matches!(self.kind, CrossingKind::Junction | CrossingKind::Zebra) && !self.closed
    }

    /// [walk-crossings] What a route pays over the edge's length to cross
    /// here (None: it may not): a jaywalk only for a jaywalker over a quiet street;
    /// a roundabout's ring at a premium; never one shut
    /// or closed.
    pub fn route_cost(&self, jaywalk: bool) -> Option<f32> {
        if self.closed || self.shut {
            return None;
        }
        let mut cost = 0.0;
        if self.kind == CrossingKind::Jay {
            // [r27-crossings] Never over more than
            // `crossing_rule::JAY_MAX_LANES` lanes (a quiet street).
            if !jaywalk || self.lanes > crate::crossing_rule::JAY_MAX_LANES {
                return None;
            }
            cost += JAY_PENALTY;
        }
        if self.ring && self.kind == CrossingKind::Informal {
            cost += RING_CROSS_PENALTY;
        }
        // [tools] At grade under a footbridge: the bridge is worth a little
        // climbing.
        if self.bridged || self.near_bridge {
            cost += BRIDGED_GRADE_PENALTY;
        }
        Some(cost)
    }
}

#[derive(Clone, Debug, Default)]
pub struct WalkGraph {
    pub nodes: Vec<WalkNode>,
    pub adj: Vec<Vec<WalkEdge>>,
    pub version: u64,
    /// Park benches: node, lot, and the direction a sitter faces.
    pub benches: Vec<(u32, LotId, f32)>,
    /// Every crossing; `WalkEdge::cross` indexes it.
    pub crossings: Vec<Crossing>,
    /// Grid over `nodes`, built at the end of `build`. `nearest` falls back
    /// to a scan if the node list has grown since.
    index: Grid,
    /// Crossing by the exact positions of its two ends, either way round,
    /// so a walker's path (a list of node positions) can find its crossings.
    cross_at: crate::hash::PosMap<[u32; 4], u32>,
    /// Indices into `benches` by lot, built with them, so a park's seats
    /// are counted without a scan of every bench in town.
    bench_lots: HashMap<LotId, Vec<u32>>,
    /// [tools] Every raised walkway edge once (lower node first), for
    /// drawing and for how high a walker on one stands.
    pub raised: Vec<(u32, u32)>,
    /// [tools] The footbridges: one per bridged crossing.
    pub footbridges: Vec<Footbridge>,
    /// [pt-walk] Corner decks joining two footbridges' ends (their tops).
    pub footbridge_links: Vec<[Vec2; 2]>,
    /// [r40-junction] The crossings (their middles) whose footbridge the
    /// player built but which has no room now (`footbridge_plan`: the
    /// streets changed and left no pavement for its stairs). The rule is
    /// kept and the crosswalk is open; the app tells the player.
    pub unbuilt_footbridges: Vec<Vec2>,
    /// [tools] Level of each raised node by its exact position.
    raised_at: crate::hash::PosMap<(u32, u32), f32>,
    /// [r45-crowd] How high the footbridges' decks and steps are
    /// (`World::lay_walk_floors`, once the graph is the city's).
    pub floors: BridgeFloors,
    /// And the steps down to the beaches.
    pub steps: GroundSteps,
    /// [r4-metroloop] The footprint of every deck (`WalkNode::deck`): the
    /// way's ends, their levels and how far out from its centre line the
    /// deck and its pavements reach. Under or on it, a point may be up on
    /// the deck; anywhere else it is on the ground.
    pub(super) decks: Vec<(Vec2, Vec2, f32, f32, f32)>,
    /// [r4-metroloop] Every node by its exact position: (`deck`, `lifted`).
    on_deck_at: crate::hash::PosMap<(u32, u32), (bool, bool, Option<(SegmentId, f32)>)>,
    /// [park-paths] Where a player path may join the walkways of a park or
    /// other public grounds (`add_grounds`): the Path tool's snap points,
    /// and the ones a path is joined to.
    pub junctions: Vec<GroundsJunction>,
    /// [under-construction] Lots whose building is not open yet (a site,
    /// or coming down), sorted: their park walkways and grounds gates are
    /// shut to anyone not already inside (`route_nodes_with`). Kept by
    /// `World::refresh_closed_grounds`, not by `build`.
    pub closed: Vec<LotId>,
    /// [pt-walk] Connected component of each node over every edge (jaywalks
    /// and gates included), from `compute_components` once the graph is
    /// complete (`World::build_walk_graph`); empty until then. A route
    /// between two components is refused without a search.
    pub comp: Vec<u32>,
    /// [r6-perf] Routes already searched (`route_nodes_with`).
    routes: route::RouteMemo,
}

#[cfg(test)]
mod tests;
