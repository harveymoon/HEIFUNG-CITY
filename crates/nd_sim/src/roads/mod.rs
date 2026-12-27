//! Road network: a node/segment graph with snapping, intersection splitting
//! and A* pathfinding.

use crate::geom::Grid;
use glam::Vec2;
use serde::{Deserialize, Serialize};
use std::sync::OnceLock;
use std::cmp::Ordering;
use std::collections::{BinaryHeap, HashMap};
pub use diff::{full_rebuild, RoadDiff, DIFF_CELL, DIFF_REACH};
#[cfg(any(test, feature = "probes"))]
pub use diff::set_full_rebuild;

pub use crate::geom::{project_on_segment, segment_intersection, segment_intersection_closed};

mod bends;
mod build;
mod diff;
mod index;
mod grade;
mod path;
mod profile;
mod ramps;
mod ring;
mod rules;
mod traps;

pub use bends::*;
pub use grade::*;
pub use profile::*;
pub use ramps::*;
pub use ring::*;
pub use rules::{CROSSING_LEVEL_SLACK, SHARP_TURN_WARN, TERRAIN_FIT_WARN, TERRAIN_REFUSE};
pub use traps::*;

/// Cell size of the segment index. Road pieces are 7 m (curves) to a few
/// hundred metres (straight roads); a nearest query reads a 3x3 block of
/// cells in the common case.
const SEGMENT_CELL: f32 = 40.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub struct NodeId(pub u32);

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub struct SegmentId(pub u32);

/// Nodes closer than this are merged when roads are drawn.
pub const SNAP_RADIUS: f32 = 5.0;
/// [interchange] A vertex this close to a node was put on it (snapped by
/// the tool), not merely drawn near it.
pub const SNAP_EXACT: f32 = 1.0;
pub const LANE_WIDTH: f32 = 3.5;
/// Extra asphalt beyond the lanes (sidewalk / shoulder).
pub const SHOULDER: f32 = 1.5;
/// How far a road end may be dropped from an existing road and still join it.
pub const END_SNAP_RADIUS: f32 = 9.0;
/// [r10-walk-kerb] How far round a path end the network looks for a street
/// whose pavement it may lie on (`end_target`): the half width of an 8-lane
/// avenue and its pavement, with room to spare.
pub const PAVEMENT_REACH_MAX: f32 = 24.0;
/// [r4-flags-look] A way's end never snaps back onto its own pieces within
/// this distance along it (a curve's last samples lie closer together than
/// the snap radius); further back, it joins itself like any other road.
pub const OWN_END_REACH: f32 = 4.0 * END_SNAP_RADIUS;
/// [r4-crossings] The shortest piece a street is cut into where a path
/// ends on it or a way passes under it: closer than this to one of the
/// street's nodes, the path joins that node and the way below gets no
/// vertex over it. A piece shorter than a junction's radius (the widest
/// half width plus a metre) leaves its lanes no length: Harvey's ring had a
/// 1.9 m piece beside a junction, where an underpass passed under it.
pub const MIN_PIECE: f32 = 6.0;
/// [r4-flags-sim] Street nodes closer than this at about one level are one
/// junction (`RoadNetwork::weld_close_street_nodes`).
pub const WELD_RADIUS: f32 = 3.0;
/// [r4-crossings] A path ending on a street this close (along it) to where
/// another path already meets that street joins it there: two paths drawn
/// to either pavement a few steps apart meet the street at one point and
/// share one crossing, instead of cutting it twice.
pub const PATH_MEETS: f32 = 8.0;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Node {
    pub pos: Vec2,
    pub segments: Vec<SegmentId>,
    /// Height above the natural ground the player drew the way at here, in
    /// metres: 0 at grade, positive on a viaduct, negative in a cutting.
    /// Old saves load at grade.
    #[serde(default)]
    pub level: f32,
}

/// What a road carries. Streets have car lanes and pavements; paths are for
/// people on foot and on bikes only.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum RoadKind {
    #[default]
    Street,
    Path,
    /// A railway: trains only, single track.
    Rail,
}

/// [r34-offroad] What a street is surfaced with (Harvey 2026-12-03:
/// "gravel and offroads. only special trucks and off-road vehicles can ride
/// on these roads they are bumpy and traffic moves slower. fancy districts
/// cant zone on it."). Paved is every street before; a Gravel road or a
/// Dirt track is a cheap rural way with no kerbs and no pavements, slow
/// and bumpy, open only to off-road capable vehicles
/// (`crate::vehicle::offroad_capable`), fronting only low-tier lots
/// (`zoning::Parcel::track_only`). Kept per way in the plan
/// (`World::way_surfaces`) and on each piece laid for it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub enum WaySurface {
    #[default]
    Paved,
    /// Graded gravel: crushed stone, two wheel ruts, dust in dry weather.
    Gravel,
    /// A dirt track: bare earth, deep ruts and a grass crown, mud in rain.
    Dirt,
}

impl WaySurface {
    pub const ALL: [WaySurface; 3] = [WaySurface::Paved, WaySurface::Gravel, WaySurface::Dirt];

    pub fn is_paved(&self) -> bool {
        *self == WaySurface::Paved
    }

    /// Gravel or dirt: an off-road way.
    pub fn is_track(self) -> bool {
        self != WaySurface::Paved
    }

    pub fn key(self) -> &'static str {
        match self {
            WaySurface::Paved => "paved",
            WaySurface::Gravel => "gravel",
            WaySurface::Dirt => "dirt",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            WaySurface::Paved => "Paved",
            WaySurface::Gravel => "Gravel road",
            WaySurface::Dirt => "Dirt track",
        }
    }

    pub fn parse(s: &str) -> Option<WaySurface> {
        let s = s.trim().to_ascii_lowercase();
        match s.as_str() {
            "paved" | "asphalt" | "street" => Some(WaySurface::Paved),
            "gravel" | "gravel road" => Some(WaySurface::Gravel),
            "dirt" | "dirt track" | "track" | "offroad" | "off-road" => Some(WaySurface::Dirt),
            _ => None,
        }
    }

    /// The speed limit on it, m/s: 40 km/h on gravel, 25 km/h on dirt (a
    /// paved street's is `traffic::ROAD_SPEED`, 47 km/h).
    pub fn speed_limit(self) -> Option<f32> {
        match self {
            WaySurface::Paved => None,
            WaySurface::Gravel => Some(40.0 / 3.6),
            WaySurface::Dirt => Some(25.0 / 3.6),
        }
    }

    /// How rough it rides (`traffic::Lane::rough`, 0..1): drivers keep
    /// under the limit and the bodies bob (`road_wear::slow_factor`).
    pub fn roughness(self) -> f32 {
        match self {
            WaySurface::Paved => 0.0,
            WaySurface::Gravel => 0.35,
            WaySurface::Dirt => 0.6,
        }
    }
}

/// [r34-offroad] Paving a gravel road or a dirt track into a street, per
/// metre of way and lane: the base course made good, kerbs, pavements,
/// asphalt and drains. (Drawing any street is free, a track as a paved
/// one; a track is cheap to keep: the road crews never resurface it,
/// `road_wear`. Paving keeps the lots and buildings along the way, which
/// pulling it up and drawing a street again would not.)
pub const PAVE_COST_PER_M_LANE: f32 = 55.0;
/// [r34-offroad] The half shoulder a gravel road keeps beyond its lanes (a
/// dirt track has none): a paved street's is `SHOULDER`.
pub const TRACK_SHOULDER: f32 = 0.5;

/// Half the corridor of a single track: ballast shoulder to ballast shoulder.
pub const RAIL_HALF_WIDTH: f32 = 2.4;
/// [r41-rail] Between the centers of the two tracks of a double-track
/// line (one track each way), meters: the "six-foot" of standard-gauge
/// lines (4.0 m on UK and most EU main lines).
pub const TRACK_SPACING: f32 = 4.0;
/// [r41-rail] Half the land a railway takes, one track or two: the second
/// track takes the single track's meter of verge, so doubling a line in
/// place moves no lot, building or road (two tracks 4 m apart with their
/// 2.6 m sleepers are 6.6 m over the sleeper ends).
pub const RAIL_CORRIDOR: f32 = RAIL_HALF_WIDTH + 1.0;
/// Half the width of a path, in metres.
pub const PATH_HALF_WIDTH: f32 = 1.6;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Segment {
    pub a: NodeId,
    pub b: NodeId,
    /// Lanes running a -> b.
    pub lanes_fwd: u8,
    /// Lanes running b -> a.
    pub lanes_bwd: u8,
    pub alive: bool,
    #[serde(default)]
    pub kind: RoadKind,
    /// Carried over water on a deck (set by the world from the landscape
    /// when the network is rebuilt).
    #[serde(default)]
    pub bridge: bool,
    /// Drawn above the ground (`VIADUCT_LEVEL` or more at an end): a deck
    /// on pillars rather than an embankment. Viaducts are `bridge`s too.
    #[serde(default)]
    pub viaduct: bool,
    /// Drawn deep below the ground at both ends (`TUNNEL_LEVEL` or lower):
    /// a bored tunnel. It cuts no parcels, fronts no lots, has no
    /// pavements, and leaves whatever stands above it alone.
    #[serde(default)]
    pub tunnel: bool,
    /// A piece of a roundabout's ring (`RoadNetwork::rings`). A ring is a
    /// one-way street of up to three lanes, so without this a three-lane
    /// ring would pass for a highway carriageway (grade-separated, fast,
    /// fronting nothing). Set as the ring is laid and on load
    /// (`RoadNetwork::classify`).
    #[serde(default)]
    pub ring: bool,
    /// A highway slip road (`RoadNetwork::classify`): a one-way street
    /// joined to a highway carriageway, up to where it meets a two-way
    /// street. Like the highway it fronts nothing (no parcels, no kerb
    /// parking), has hard shoulders instead of pavements and nobody walks
    /// on it; its lanes ease their speed from the highway's to the
    /// street's along its length (`traffic::LaneNetwork::ramp_profiles`).
    #[serde(default)]
    pub ramp: bool,
    /// [w1-roads] The road's use as the player set it: `Some(true)` cars
    /// only, `Some(false)` mixed (a street with pavements, whatever its
    /// lanes), `None` a road from before it was set, its use read from its
    /// lanes as it always was (`RoadUse::of`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub car_only: Option<bool>,
    /// [sc-street] A piece of a way laid since the scale pass: where this
    /// way crosses another, the upper way is lifted to the full
    /// `landscape::UNDERPASS_CLEARANCE` (5 m headroom and the deck). Pieces
    /// of the ways of an older save (`World::legacy_ways`, laid with
    /// `laying_legacy`; unset in that save's own network) keep the 4.5 m
    /// they were built to (`landscape::UNDERPASS_LEGACY`) while both ways
    /// of a crossing are old, so a city does not change shape on load.
    /// Pieces of a split way keep its value.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub full_headroom: bool,
    /// [r25-roadfix] (A2) The plan's way (a road, path or railway gesture,
    /// or a roundabout's ring) whose laying made this piece, as the
    /// gesture's number; pieces of a split way keep it, a piece two ways
    /// share is the first one's. Bulldoze takes the pieces of the road
    /// under the pointer by it (`World::road_piece_at`). None in a network
    /// laid before it was kept until `World::after_load` fills it in.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub way: Option<u64>,
    /// [r34-offroad] Its surface (`WaySurface`): paved, or a gravel road or
    /// dirt track, as its way was drawn (`World::way_surfaces`).
    #[serde(default, skip_serializing_if = "WaySurface::is_paved")]
    pub surface: WaySurface,
}

impl Segment {
    pub fn lanes(&self) -> u8 {
        self.lanes_fwd + self.lanes_bwd
    }

    pub fn is_street(&self) -> bool {
        self.kind == RoadKind::Street
    }

    pub fn is_rail(&self) -> bool {
        self.kind == RoadKind::Rail
    }

    /// [r41-rail] Its tracks, a railway's (`WaySpec::tracks`): two on a
    /// double-track line, else one.
    pub fn tracks(&self) -> u8 {
        self.spec().tracks()
    }

    /// A highway carriageway ([`WayProfile::highway`]): fast, fronts no
    /// lots, and grade-separated: other ways cross it without a junction
    /// unless an end is dropped on it (a ramp).
    pub fn is_highway(&self) -> bool {
        self.profile().highway
    }

    /// [w1-roads] What it carries ([`WayProfile::road_use`]).
    pub fn road_use(&self) -> RoadUse {
        self.profile().road_use()
    }

    /// For cars only ([`WayProfile::motorway`]): a highway, a slip road, or
    /// a street set to cars only. No pavements; fronts nothing.
    pub fn is_motorway(&self) -> bool {
        self.profile().motorway
    }

    /// [interchange] Its part in grade separation (`separated`).
    pub fn class(&self) -> WayClass {
        self.profile().class()
    }

    /// A bus stop may stand at its kerb ([`WayProfile::stops`]).
    pub fn stop_allowed(&self) -> bool {
        self.profile().stops()
    }

    /// A way for traffic only or a bored tunnel ([`WayProfile::fronts_nothing`]):
    /// it fronts no parcels, takes no kerb parking (legal or not), and gets
    /// no RVs, camps or litter beside it.
    pub fn fronts_nothing(&self) -> bool {
        self.profile().fronts_nothing()
    }

    /// [walk-networks] People may walk (and ride) along it ([`WayProfile::walkable`]).
    pub fn walkable(&self) -> bool {
        self.profile().walkable()
    }

    /// Half the width of its carriageway ([`Widths::carriageway`]).
    pub fn half_width(&self) -> f32 {
        self.widths().carriageway
    }

    /// Half the corridor the way takes from the land ([`Widths::corridor`]).
    pub fn corridor_half_width(&self) -> f32 {
        self.widths().corridor
    }
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct RoadNetwork {
    pub nodes: Vec<Node>,
    pub segments: Vec<Segment>,
    /// Incremented on every change so renderers can cheaply detect updates.
    pub version: u64,
    /// Grid over the segments, built on the first nearest query after a
    /// change. `link` adds each new piece to it ([r28-plancheck]); a piece
    /// that dies stays in it (every query skips dead pieces); a weld that
    /// moves pieces' ends drops it.
    #[serde(skip)]
    index: OnceLock<Grid>,
    /// Roundabouts built into the network (set by the world's rebuild):
    /// their ring pieces are one-way streets on the circle.
    #[serde(default)]
    pub rings: Vec<Ring>,
    /// Set while a ring's own polyline is being laid, so its pieces are
    /// flagged `ring` and never treated as a highway while they are cut in.
    #[serde(skip)]
    laying_ring: bool,
    /// [w1-roads] The use of the way being laid (`add_polyline_use`).
    #[serde(skip)]
    laying_use: Option<bool>,
    /// [sc-street] Set while a way of an older save is laid
    /// (`World::legacy_ways`): its pieces are not `full_headroom`.
    #[serde(skip)]
    pub laying_legacy: bool,
    /// [r25-roadfix] The plan's way being laid (`Segment::way`).
    #[serde(skip)]
    pub laying_way: Option<u64>,
    /// [r34-offroad] The surface of the way being laid (`Segment::surface`).
    #[serde(skip)]
    pub laying_surface: WaySurface,
    /// [r25-site2] Roads of the plan that could not be laid (a point not on
    /// the map, a line that grew without bound while it was eased): one
    /// line each, for the plan's warnings. Not saved.
    #[serde(skip)]
    pub faults: Vec<String>,
    /// [r32-edit] Grid over the nodes (`index.rs`), built on the first
    /// query and kept up to date by `push_node`.
    #[serde(skip)]
    node_index: OnceLock<index::NodeGrid>,
    /// [r32-edit] Pieces made, killed or moved since the derived flags
    /// were last set, and the nodes and pieces pushed since (`classify`).
    #[serde(skip)]
    dirty: Vec<u32>,
    #[serde(skip)]
    pushed: (usize, usize),
    #[serde(skip)]
    classified: Option<index::Classified>,
    /// [r32-edit] (Step 6.3) What the rebuild that made this network
    /// changed from the one before (`World::rebuild_from_master`): empty
    /// for a network laid otherwise (a load) or unchanged by an implement.
    #[serde(skip)]
    pub changed: std::sync::Arc<RoadDiff>,
    /// [r34-offroad] `has_tracks`, worked out once per count of pieces.
    #[serde(skip)]
    tracks_seen: TrackCount,
    /// [r41-rail] (second pass) Near tracks bent out round the stations'
    /// island platforms (`rail::TrackBend`): set by the world from its
    /// stations (`World::refresh_rail_links`), read by the trains
    /// (`rail::running_line`) and the street mesh, so both follow the
    /// same track. Not saved: worked out again on load.
    #[serde(skip)]
    pub rail_bends: Vec<crate::rail::TrackBend>,
}

/// [r34-offroad] The answer of `RoadNetwork::has_tracks` and the count of
/// pieces it was worked out for: `(pieces + 1) << 1 | any`, 0 for not yet.
/// A piece's surface is set only when it is pushed (`link`, a split
/// copying its parent's), so the answer holds while the count does.
#[derive(Debug, Default)]
struct TrackCount(std::sync::atomic::AtomicU64);

impl Clone for TrackCount {
    fn clone(&self) -> Self {
        Self(std::sync::atomic::AtomicU64::new(self.0.load(std::sync::atomic::Ordering::Relaxed)))
    }
}

/// [r47-cross] One piece of a way as it leads out from a junction (`RoadNetwork::pieces_from`).
#[derive(Clone, Copy, Debug)]
pub struct PieceOut {
    pub seg: SegmentId,
    /// Its end toward the junction, and the other one.
    pub near: NodeId,
    pub far: NodeId,
    /// How far out from the junction it begins, along the way, and how long it is, m.
    pub start: f32,
    pub len: f32,
}

impl RoadNetwork {
    /// [r34-offroad] Is any piece (alive or not) a gravel road or dirt
    /// track? The frontage checks skip their edge scan when none is.
    pub fn has_tracks(&self) -> bool {
        use std::sync::atomic::Ordering::Relaxed;
        let n = self.segments.len() as u64 + 1;
        let seen = self.tracks_seen.0.load(Relaxed);
        if seen >> 1 == n {
            return seen & 1 == 1;
        }
        let any = self.segments.iter().any(|s| s.is_track());
        self.tracks_seen.0.store(n << 1 | any as u64, Relaxed);
        any
    }

    /// The segment index, built if a change dropped it. Items are segment
    /// indices; dead segments get an empty box and are never returned.
    fn grid(&self) -> &Grid {
        self.index.get_or_init(|| {
            Grid::new(
                SEGMENT_CELL,
                self.segments.iter().map(|s| {
                    if s.alive {
                        let (a, b) = (self.node(s.a).pos, self.node(s.b).pos);
                        (a.min(b), a.max(b))
                    } else {
                        (Vec2::splat(f32::MAX), Vec2::splat(f32::MIN))
                    }
                }),
            )
        })
    }

    /// Closest point on any alive segment that passes `keep`. Exact ties go
    /// to the lower segment id, as the linear scan this replaces did.
    pub fn nearest_where(&self, p: Vec2, keep: impl Fn(&Segment) -> bool) -> Option<(SegmentId, f32, Vec2)> {
        self.nearest_where_within(p, f32::INFINITY, keep)
    }

    /// [r44-tick] `nearest_where` no further off than `reach`: never searches
    /// further out for want of one near by.
    pub fn nearest_where_within(&self, p: Vec2, reach: f32, keep: impl Fn(&Segment) -> bool) -> Option<(SegmentId, f32, Vec2)> {
        let (i, _) = self.grid().nearest_within(p, reach, |i| {
            let seg = &self.segments[i as usize];
            if !seg.alive || !keep(seg) {
                return f32::INFINITY;
            }
            let (a, b) = (self.node(seg.a).pos, self.node(seg.b).pos);
            let d = p.distance(project_on_segment(p, a, b).1);
            if d <= reach { d } else { f32::INFINITY }
        })?;
        let sid = SegmentId(i);
        let (a, b) = self.segment_points(sid);
        let (t, q) = project_on_segment(p, a, b);
        Some((sid, t, q))
    }
    /// [footbridge] Live segments whose bounding box comes within `r` of
    /// `p` (a box query on the segment grid: never searches further out).
    /// [r6-perf] Live segments whose box touches `(lo, hi)`.
    pub fn segments_near_box(&self, lo: Vec2, hi: Vec2) -> Vec<SegmentId> {
        self.grid().in_box(lo, hi).into_iter().filter(|&i| self.segments[i as usize].alive).map(SegmentId).collect()
    }

    pub fn segments_near(&self, p: Vec2, r: f32) -> Vec<SegmentId> {
        self.grid().in_box(p - Vec2::splat(r), p + Vec2::splat(r)).into_iter().filter(|&i| self.segments[i as usize].alive).map(SegmentId).collect()
    }

    /// [r40-junction] (PT31-5) The street at grade whose asphalt (its
    /// carriageway, `inset` in from the curb) is under `p`, if any, other
    /// than the pieces `skip` names. One rule for all that stands beside a
    /// street (footbridge stairs and columns, food trucks and their queues,
    /// bike racks, stops): it never stands there. Its limit: only the
    /// street pieces' own strips (which reach their nodes' middles) count,
    /// not the paved corner fillets between two arms of a junction, nor
    /// highways and ramps; the drawn junction shapes live in `nd_procgen`.
    pub fn asphalt_at(&self, p: Vec2, inset: f32, skip: impl Fn(SegmentId) -> bool) -> Option<SegmentId> {
        self.segments_near(p, 16.0).into_iter().find(|&sid| {
            let s = self.segment(sid);
            if !s.is_street() || s.tunnel || skip(sid) {
                return false;
            }
            let (a, b) = self.segment_points(sid);
            let (t, q) = crate::geom::project_on_segment(p, a, b);
            q.distance(p) < s.half_width() - inset && self.segment_level(sid, t).abs() < GRADE_SEPARATION
        })
    }

    /// [r40-junction] Whether `p` is on any street's asphalt (`asphalt_at`).
    pub fn on_asphalt(&self, p: Vec2) -> bool {
        self.asphalt_at(p, 0.0, |_| false).is_some()
    }

    /// A node by id. An id kept from another network (ids are renumbered by
    /// every rebuild) panics, naming the line that asked for it: a crash log
    /// of a player's build has no other way to tell.
    #[track_caller]
    pub fn node(&self, id: NodeId) -> &Node {
        &self.nodes[id.0 as usize]
    }

    /// A segment by id, as [`node`](Self::node); `try_segment` for one that
    /// may be gone.
    #[track_caller]
    pub fn segment(&self, id: SegmentId) -> &Segment {
        &self.segments[id.0 as usize]
    }

    /// A segment by id, or None when the id is from another network (ids
    /// are renumbered by every rebuild) or the segment is gone.
    pub fn try_segment(&self, id: SegmentId) -> Option<&Segment> {
        self.segments.get(id.0 as usize).filter(|s| s.alive)
    }

    #[track_caller]
    pub fn segment_points(&self, id: SegmentId) -> (Vec2, Vec2) {
        let s = self.segment(id);
        (self.node(s.a).pos, self.node(s.b).pos)
    }

    pub fn alive_segments(&self) -> impl Iterator<Item = (SegmentId, &Segment)> {
        self.segments
            .iter()
            .enumerate()
            .filter(|(_, s)| s.alive)
            .map(|(i, s)| (SegmentId(i as u32), s))
    }

    pub fn is_empty(&self) -> bool {
        !self.segments.iter().any(|s| s.alive)
    }

    pub fn node_near(&self, p: Vec2, radius: f32) -> Option<NodeId> {
        let mut best: Option<(f32, NodeId)> = None;
        for (i, n) in self.nodes.iter().enumerate() {
            let d = n.pos.distance(p);
            if d <= radius && best.map_or(true, |(bd, _)| d < bd) {
                best = Some((d, NodeId(i as u32)));
            }
        }
        best.map(|(_, id)| id)
    }

    /// [tools] A raised piece high enough at both ends to span over the
    /// lots under it (`pillars::SPAN_LEVEL`): it takes no corridor from
    /// the parcels; its columns stand where there is room
    /// (`crate::pillars`).
    pub fn spans_lots(&self, sid: SegmentId) -> bool {
        let s = self.segment(sid);
        !s.tunnel && self.node(s.a).level >= crate::pillars::SPAN_LEVEL && self.node(s.b).level >= crate::pillars::SPAN_LEVEL
    }

    /// Level of a segment `t` of the way from its `a` end.
    pub fn segment_level(&self, sid: SegmentId, t: f32) -> f32 {
        let s = self.segment(sid);
        let (la, lb) = (self.node(s.a).level, self.node(s.b).level);
        la + (lb - la) * t.clamp(0.0, 1.0)
    }

    /// Closest point on any alive way that `kind` can join.
    pub fn nearest_of_kind(&self, p: Vec2, kind: RoadKind) -> Option<(SegmentId, f32, Vec2)> {
        self.nearest_where(p, |seg| Self::joins(seg.kind, kind))
    }

    /// Closest point on the railway.
    pub fn nearest_rail(&self, p: Vec2) -> Option<(SegmentId, f32, Vec2)> {
        self.nearest_of_kind(p, RoadKind::Rail)
    }

    /// Number of alive streets at a node (paths do not count).
    pub fn street_degree(&self, n: NodeId) -> usize {
        self.streets_at(n).count()
    }

    /// The alive streets at a node (paths and track left out), in the
    /// node's own order.
    pub fn streets_at(&self, n: NodeId) -> impl Iterator<Item = SegmentId> + '_ {
        self.node(n).segments.iter().copied().filter(|&s| self.segment(s).alive && self.segment(s).is_street())
    }

    /// The unit direction of segment `sid` away from `node`: from its `a`
    /// end when `node` is `a`, else from its `b` end.
    pub fn away_dir(&self, sid: SegmentId, node: NodeId) -> Vec2 {
        let (a, b) = self.segment_points(sid);
        (if self.segment(sid).a == node { b - a } else { a - b }).normalize_or_zero()
    }

    /// [r47-cross] The pieces that the way leaving `node` as `first` leads out over: on over
    /// each joint where it goes on as one other way of its kind (a curve is laid in pieces of
    /// a few meters), to the next junction, dead end or crossing.
    pub fn pieces_from(&self, node: NodeId, first: SegmentId) -> impl Iterator<Item = PieceOut> + '_ {
        let piece = |seg: SegmentId, near: NodeId, start: f32| {
            let s = self.segment(seg);
            let far = if s.a == near { s.b } else { s.a };
            PieceOut { seg, near, far, start, len: self.node(near).pos.distance(self.node(far).pos) }
        };
        let on = move |p: &PieceOut| {
            let mut others = self.node(p.far).segments.iter().copied().filter(|&o| o != p.seg && self.segment(o).alive);
            let (Some(o), None) = (others.next(), others.next()) else { return None };
            (self.segment(o).kind == self.segment(p.seg).kind).then(|| piece(o, p.far, p.start + p.len))
        };
        // (A loop with no junction on it never ends.)
        std::iter::successors(Some(piece(first, node, 0.0)), on).take(200)
    }

    /// Closest point on any alive street (paths excluded): where a car can be.
    pub fn nearest_street(&self, p: Vec2) -> Option<(SegmentId, f32, Vec2)> {
        self.nearest_where(p, Segment::is_street)
    }

    /// [r47-small] The curb of street `sid` on the side of `p`, abreast of `q` on its middle
    /// line (`nearest_street`): where a car stops for a place off the street.
    pub fn curb_toward(&self, sid: SegmentId, q: Vec2, p: Vec2) -> Vec2 {
        q + (p - q).clamp_length_max(self.segment(sid).half_width())
    }

    /// Closest point on any alive street or path (never the railway).
    pub fn nearest_on_network(&self, p: Vec2) -> Option<(SegmentId, f32, Vec2)> {
        self.nearest_where(p, |seg| !seg.is_rail())
    }

    /// Alive segments whose bounding box touches `(lo, hi)`, ascending.
    pub fn segments_in_box(&self, lo: Vec2, hi: Vec2) -> impl Iterator<Item = SegmentId> + '_ {
        self.grid().in_box(lo, hi).into_iter().map(SegmentId).filter(move |&s| self.segments[s.0 as usize].alive)
    }

    /// Endpoint of `sid` closest to parameter `t`.
    pub fn nearest_endpoint(&self, sid: SegmentId, t: f32) -> NodeId {
        let s = self.segment(sid);
        if t < 0.5 {
            s.a
        } else {
            s.b
        }
    }
}

#[cfg(test)]
mod tests;
