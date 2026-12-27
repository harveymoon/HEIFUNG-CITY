//! The lane network built from the road network: lanes per segment,
//! junctions with their approaches and connector lanes.

use super::*;
use crate::geom;

#[derive(Clone, Debug)]
pub struct Intersection {
    pub node: NodeId,
    pub radius: f32,
    /// Streets meeting here, exits included.
    pub approaches: usize,
    /// Signal phases, each the approaches (with incoming lanes) that share
    /// a green: opposite approaches go together, left turns yielding to
    /// oncoming traffic. A one-way exit never gets a phase of its own in
    /// which nothing can move.
    pub phases: Vec<Vec<usize>>,
    /// Index into `phases` of the group that has the green.
    pub phase: usize,
    /// The approach straight across, per approach, if it feeds the junction.
    pub opposite: Vec<Option<usize>>,
    /// Seconds of protected left arrow at the start of the current green
    /// (0 for none): only left turns go, oncoming traffic has red.
    pub arrow: f32,
    /// Left turns made here and the time their drivers stood waiting.
    pub left_turns: u32,
    pub left_wait_sum: f32,
    pub left_wait_max: f32,
    pub timer: f32,
    pub connectors: Vec<(LaneId, usize)>,
    /// Road lanes ending here, with their approach index.
    pub incoming: Vec<(LaneId, usize)>,
    pub signalized: bool,
    /// [tools] Green seconds per phase (the player's, from the
    /// Intersection editor; `GREEN_SECONDS` by default).
    pub greens: Vec<f32>,
    /// [tools] When the protected left arrow runs, and for how long.
    pub arrow_mode: crate::junctions::LeftArrow,
    pub arrow_len: f32,
    /// [tools] Set by a junction rule: the player chose signals or none.
    pub ruled: bool,
    /// [r29-cycling] The arms (by approach index) with someone on foot
    /// waiting at (or on) the crosswalk over them (`PedTraffic::walk_calls`,
    /// a bit each): each green starts with a leading walk interval
    /// (`LEADING_WALK_S`) for those crosswalks, and only the turns out over
    /// one of them wait it out.
    pub lpi: u64,
    /// [r29-cycling] The streets of each approach, in approach order (the
    /// approach a connector leads out by, a bike's way in at a junction
    /// with no crosswalk).
    pub arms: Vec<SegmentId>,
    /// [fourth fix pass] Seconds this green has been stretched past its
    /// set length for a bike queue still leaving its stop line
    /// (`LaneNetwork::step_signals`); 0 at each phase's start.
    pub ext: f32,
}

impl Intersection {
    /// [fourth fix pass] One cycle of its lights at their set greens, with
    /// the clearances (seconds).
    pub fn cycle_s(&self) -> f32 {
        (0..self.phases.len()).map(|k| self.green_of(k) + CLEARANCE_SECONDS).sum()
    }

    /// When the green now running ends (the arrow, the set green and any
    /// stretch for a bike queue).
    pub fn green_end(&self) -> f32 {
        self.arrow + self.green() + self.ext
    }

    /// Green seconds of the phase now running.
    pub fn green(&self) -> f32 {
        self.green_of(self.phase)
    }

    /// Green seconds of phase `k`.
    pub fn green_of(&self, k: usize) -> f32 {
        self.greens.get(k).copied().filter(|g| *g > 0.0).unwrap_or(GREEN_SECONDS)
    }

    /// The default protected arrow, for the editor.
    pub const DEFAULT_ARROW: f32 = ARROW_SECONDS;
}

/// The lanes of one street arriving at a junction, with their arrows.
#[derive(Clone, Debug)]
pub struct Approach {
    pub node: NodeId,
    pub segment: SegmentId,
    /// Leftmost first.
    pub lanes: Vec<LaneId>,
    /// Movements this junction offers from here.
    pub exits: u8,
    pub arrows: Vec<u8>,
    /// Set by the player (`JunctionSettings::lanes`): not revised from demand.
    pub fixed: bool,
    /// Recent left, straight and right turns, decaying.
    pub counts: [f32; 3],
    /// [r23-roads] (GAP-6) Who gives way here when the junction has no
    /// signals (`LaneNetwork::assign_controls`, then the player's rule).
    pub control: Control,
    /// [r26-lanepaths] The player's paths: per lane (leftmost first) the
    /// exit streets it may drive into (its own for the U-turn). Over the
    /// arrows when set (`traffic/paths.rs`).
    pub paths: Option<Vec<Vec<SegmentId>>>,
}

/// [r23-roads] (GAP-6) An approach's part at a junction without signals.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Control {
    /// Equal roads: whoever is in the junction first goes first.
    #[default]
    Open,
    /// On the main road: gives way to nobody waiting on a side road.
    Major,
    /// Gives way to traffic coming along the main road.
    GiveWay,
    /// Stops at the line, then gives way.
    Stop,
}

/// [r23-roads] (GAP-6) How big a road is, for who has priority where it
/// meets others: highways and slip roads, then avenues (three lanes or
/// more), streets, and one-lane lanes.
pub fn road_rank(roads: &RoadNetwork, seg: SegmentId) -> u8 {
    let s = roads.segment(seg);
    if s.is_highway() || s.ramp {
        3
    } else if s.lanes() >= 3 {
        2
    } else if s.lanes() >= 2 {
        1
    } else {
        0
    }
}

#[derive(Clone, Debug, Default)]
pub struct LaneNetwork {
    pub lanes: Vec<Lane>,
    pub intersections: Vec<Intersection>,
    pub segment_lanes: crate::hash::FastMap<SegmentId, Vec<LaneId>>,
    pub node_radius: Vec<f32>,
    /// [interchange] Lanes of an arm ending further out than its node's
    /// radius (`walk::stop_back`: a sharp fork's stop line), by (node, arm).
    pub stop_back: crate::hash::FastMap<(NodeId, SegmentId), f32>,
    /// Index into `intersections` per node, `usize::MAX` for none.
    pub node_intersection: Vec<usize>,
    pub approaches: Vec<Approach>,
    pub version: u64,
    /// Bumped whenever lane arrows change (for drawing them).
    pub arrows_version: u64,
    /// [fix/roads-tools] Bumped whenever a junction's signals may have been
    /// switched on or off without a lane rebuild (the Intersection editor),
    /// so the signal heads and poles are drawn again.
    pub signals_version: u64,
    /// Roundabout lanes and junctions (see `apply_roundabouts`).
    pub rings: RingLanes,
    /// [tolls] Some lane has a toll booth (skips the toll checks when none does).
    pub tolls: bool,
    /// [toll-inspect] Every booth and where it stands (set with the lanes'
    /// tolls), for telling who drove round one.
    pub toll_points: Vec<(u32, Vec2)>,
    /// [rail-crossing] Some connector is closed for a level crossing (skips
    /// the crossing checks when none is).
    pub rail_closed_any: bool,
    /// [r34-offroad] Some lane is a gravel road or dirt track
    /// (`Lane::track`): the route searches skip the track rule when none is.
    pub has_tracks: bool,
    /// [r42-transit] Some lane is a bus lane (`Lane::bus`): the route
    /// searches and lane changes skip the bus lane rule when none is.
    pub has_bus_lanes: bool,
    /// [r4-flags-sim] Per lane: no way out of it to the rest of the roads
    /// (`mark_traps`).
    pub trap: Vec<bool>,
    /// [r6-perf] Per lane, what a route search reads of its shape
    /// (`LaneNetwork::lane_room`), worked out once per network.
    pub(super) room: super::routing::RoomCache,
    /// [r23-fix] Which lanes reach which (`LaneNetwork::may_reach`).
    pub(super) reach: super::reach::ReachCache,
    /// [r27-yield] Per lane (connectors only): the connectors of its
    /// junction whose path crosses or merges into its own
    /// (`build_conflicts`).
    pub conflicts: Vec<Vec<super::conflict::Conflict>>,
    /// [r30-junctions] (PT31-31) Street pieces taken into a junction
    /// (`swallow_short_arms`): too short to hold the junction's room, they
    /// have no lanes and the junction is built over them. Each maps to the
    /// street whose lanes arrive at the junction in its place (the first
    /// piece of the arm that kept its lanes).
    pub swallowed: crate::hash::FastMap<SegmentId, SegmentId>,
    /// [r47-cross] Where the lanes of such a street lead on toward the junction, by the piece
    /// and its end there: `Led`.
    pub(super) led: crate::hash::FastMap<(SegmentId, NodeId), Led>,
    /// [r30-junctions] Build as before r30, with no pieces taken into
    /// junctions: the lanes a save from then numbered its cars' routes by
    /// (`World::migrate_swallowed_arms`).
    pub legacy_arms: bool,
}

/// [r47-cross] An arm that comes in on a curve and has its crosswalk pieces farther out
/// (`walk::crosswalk_place`): its lanes end before that, and from there to where the turns
/// begin every way through the junction keeps to the street as it curves (`lead`).
#[derive(Clone, Debug, Default)]
pub(super) struct Led {
    /// How far in on their piece the lanes end, and how far out from the junction the turns
    /// begin, m.
    ends: f32,
    turns_at: f32,
    /// The middle of the street from the junction out to that piece.
    line: Vec<Vec2>,
}

/// [r30-junctions] (PT31-31) The room each arm of a junction needs (by
/// `arms` order): how far out along it its kerb lane crosses the kerb lane
/// of the arm next to it on either side, plus a metre. Two arms at a right
/// angle need the other's kerb lane offset; a sharp corner more, a wide
/// one less, and arms more than 175 degrees apart nothing. [r46-tables] And
/// never more than `ROOM_MAX`: two at next to no angle need kilometers.
pub fn arm_room(roads: &RoadNetwork, node: NodeId, arms: &[SegmentId]) -> Vec<f32> {
    let dirs: Vec<Vec2> = arms.iter().map(|&s| roads.away_dir(s, node)).collect();
    let angle = |v: Vec2| v.y.atan2(v.x);
    // The kerb lane's middle, from the street's middle.
    let kerb = |s: SegmentId| (roads.segment(s).lanes() as f32 * 0.5 - 0.5).max(0.0) * LANE_WIDTH;
    let mut order: Vec<usize> = (0..arms.len()).collect();
    order.sort_by(|&a, &b| angle(dirs[a]).total_cmp(&angle(dirs[b])).then(a.cmp(&b)));
    let mut need = vec![0.0f32; arms.len()];
    let n = order.len();
    for k in 0..n {
        let (a, b) = (order[k], order[(k + 1) % n]);
        // The corner from arm a round to arm b (anticlockwise).
        let mut gap = angle(dirs[b]) - angle(dirs[a]);
        if gap <= 0.0 {
            gap += std::f32::consts::TAU;
        }
        if gap >= 175f32.to_radians() {
            continue;
        }
        let (wa, wb) = (kerb(arms[a]), kerb(arms[b]));
        let (sin, cos) = gap.sin_cos();
        need[a] = need[a].max(((wb + wa * cos) / sin + 1.0).min(ROOM_MAX));
        need[b] = need[b].max(((wa + wb * cos) / sin + 1.0).min(ROOM_MAX));
    }
    need
}

/// The most room an arm takes up at a junction, m. (In six real cities none
/// takes more than 16.)
const ROOM_MAX: f32 = 60.0;

/// How far a piece `len` long cuts its lanes back from each end for the
/// room its junctions need (`ra` at its start, `rb` at its end): all of it,
/// or on a piece too short for both (under 2 m of lane left) each end's
/// share. [r30-junctions] One rule for the lanes (`rebuild`) and for the
/// room an arm keeps (`swallow_short_arms`).
pub(super) fn cut_back(len: f32, ra: f32, rb: f32) -> (f32, f32) {
    if len - ra - rb < 2.0 {
        let k = ((len - 2.0) / (ra + rb).max(1e-3)).clamp(0.0, 1.0);
        (ra * k, rb * k)
    } else {
        (ra, rb)
    }
}

/// [r39-roads] The least of a street lane kept between two junctions
/// (as `cut_back` keeps).
const SHORTEST_LANE: f32 = 2.0;

/// [r39-merge] The most `clear_turn_backs` takes off one end of a lane:
/// `LONGEST_CUT`, and of a lane longer than `QUEUE_LANE` only what leaves
/// that much for cars to wait on (`SHORT_CUT` at least). A way that asks
/// for more is left alone.
const SHORT_CUT: f32 = 10.0;
const LONGEST_CUT: f32 = 25.0;
const QUEUE_LANE: f32 = 20.0;

/// [r40-junction] How many pieces on past their joints `shift_ends` slides
/// a short piece's lanes, the gap it keeps at a joint between two pieces'
/// lanes, and how straight on (the cosine) the street must run there.
const CARRY_PIECES: usize = 4;
const JOINT_GAP: f32 = 0.6;
const STRAIGHT_ON: f32 = 0.9976;

/// What each street's lanes of one direction still have to give at their
/// start and their end (`clear_turn_backs`, `shift_ends`).
type CutBudget = std::collections::BTreeMap<(SegmentId, bool), [f32; 2]>;


/// [r39-roads] Whether the way `pts` from a lane heading `d_in` into one
/// heading `d_out` turns back on itself (more than 60 degrees past the
/// angle between the two, or round the other way), and then how much sooner the first lane
/// would have to end and how much later the second to start for a plain
/// turn between them.
fn turn_back(pts: &[Vec2], d_in: Vec2, d_out: Vec2) -> Option<(f32, f32)> {
    let bends = || pts.windows(3).map(|p| (p[1] - p[0]).angle_to(p[2] - p[1])).filter(|a| a.is_finite());
    let (angle, past) = (d_in.angle_to(d_out), 60f32.to_radians());
    // All its bends added up, or round the wrong way.
    if bends().map(f32::abs).sum::<f32>() < angle.abs() + past && (bends().sum::<f32>() - angle).abs() < past {
        return None;
    }
    let (p, q) = (pts[0], *pts.last()?);
    if angle.abs() < 0.35 {
        // Nearly straight on: two meters between the lanes' ends.
        let short = (2.0 - (q - p).dot(d_in)).max(0.0) * 0.5;
        return Some((short, short));
    }
    // The corner where the two lanes' lines meet, at least this far ahead
    // of the one and behind the other (a turn of 1.5 m radius at least).
    let leg = (1.5 * (angle.abs() * 0.5).tan()).clamp(0.5, 5.0);
    let denom = d_in.perp_dot(d_out);
    let a = (q - p).perp_dot(d_out) / denom;
    let b = -(q - p).perp_dot(d_in) / denom;
    Some(((leg - a).max(0.0), (leg - b).max(0.0)))
}

/// [r2-traffic] A street wide enough for a U-turn at its junctions: two
/// or more lanes each way, not a highway, slip road or roundabout.
pub(super) fn uturn_street(roads: &RoadNetwork, seg: SegmentId) -> bool {
    let s = roads.segment(seg);
    s.lanes_fwd >= 2 && s.lanes_bwd >= 2 && !s.is_highway() && !s.ramp && !s.ring
}

impl LaneNetwork {
    /// [r38-edit] The lanes `rebuild` makes of `roads`, as a network of
    /// their own to `install` (built beside other work; `legacy_arms` as
    /// the network they will replace).
    pub(crate) fn laid(roads: &RoadNetwork, legacy_arms: bool) -> Self {
        let mut net = LaneNetwork { legacy_arms, ..Default::default() };
        net.rebuild(roads);
        net
    }

    /// [r38-edit] Take `laid`'s lanes in place of these: what `rebuild`
    /// leaves alone (the signals' version, the tolls) stays, and the
    /// versions go on from this network's. (Tested against `rebuild`.)
    fn install(&mut self, laid: LaneNetwork) {
        let (version, arrows_version) = (self.version + laid.version, self.arrows_version + laid.arrows_version);
        let (signals_version, tolls, toll_points) = (self.signals_version, self.tolls, std::mem::take(&mut self.toll_points));
        // (What was looked up on the new network is kept by its version.)
        *self = LaneNetwork { version, arrows_version, signals_version, tolls, toll_points, room: Default::default(), reach: Default::default(), ..laid };
    }

    /// `rebuild`, or `install` the lanes `laid` from `roads` already.
    pub(super) fn renew(&mut self, roads: &RoadNetwork, laid: Option<LaneNetwork>) {
        match laid {
            Some(l) => self.install(l),
            None => self.rebuild(roads),
        }
    }

    pub fn rebuild(&mut self, roads: &RoadNetwork) {
        self.lanes.clear();
        self.intersections.clear();
        self.segment_lanes.clear();
        self.node_intersection = vec![usize::MAX; roads.nodes.len()];
        self.approaches.clear();
        self.stop_back.clear();
        self.version += 1;
        self.arrows_version += 1;

        // Intersection radius per node: enough to fit the widest road.
        self.node_radius = roads
            .nodes
            .iter()
            .map(|n| {
                let alive: Vec<_> = n.segments.iter().filter(|&&s| roads.segment(s).alive && roads.segment(s).is_street()).collect();
                let w = alive.iter().map(|&&s| roads.segment(s).half_width()).fold(0.0, f32::max);
                match alive.len() {
                    0 => 0.0,
                    1 => w * 0.8,
                    2 => {
                        // A bend: the sharper it is, the more room the turn needs.
                        let (sa, sb) = (*alive[0], *alive[1]);
                        let (a0, a1) = roads.segment_points(sa);
                        let (b0, b1) = roads.segment_points(sb);
                        let here = n.pos;
                        let da = (if a0.distance(here) < a1.distance(here) { a1 - a0 } else { a0 - a1 }).normalize_or_zero();
                        let db = (if b0.distance(here) < b1.distance(here) { b1 - b0 } else { b0 - b1 }).normalize_or_zero();
                        // da and db both point away from the node; straight through means da . db = -1.
                        let bend = (1.0 + da.dot(db)).clamp(0.0, 2.0) * 0.5; // 0 straight, 1 hairpin
                        (0.6 + (w + 1.0) * bend).min(w + 1.0)
                    }
                    _ => w + 1.0,
                }
            })
            .collect();
        // [rail-crossing] At a level crossing the lanes end at the stop
        // line, clear of the track: the connector spans the crossing.
        for (ni, r) in self.node_radius.iter_mut().enumerate() {
            if let Some(stop) = crate::level_crossing::stop_radius(roads, NodeId(ni as u32)) {
                *r = r.max(stop);
            }
        }
        self.rail_closed_any = false;
        self.has_tracks = false;
        self.has_bus_lanes = false;
        // [r30-junctions] (PT31-31) Short pieces in a junction's room go
        // into the junction (before the lanes are cut back to the radii).
        let swallow_joins = crate::prof!("ln.swallow", self.swallow_short_arms(roads));

        for (sid, seg) in roads.alive_segments() {
            if !seg.is_street() || self.swallowed.contains_key(&sid) {
                continue;
            }
            let (pa, pb) = roads.segment_points(sid);
            let len = pa.distance(pb);
            if len < 0.5 {
                continue;
            }
            let dir = (pb - pa) / len;
            // [interchange] At a sharp fork the lanes end at the painted stop
            // line's distance, as at any junction.
            let back = |n: NodeId| {
                let r = self.node_radius[n.0 as usize];
                self.led.get(&(sid, n)).map_or_else(|| crate::walk::stop_back(roads, n, sid, r), |led| (led.ends - r).max(0.0))
            };
            let (back_a, back_b) = (back(seg.a), back(seg.b));
            if back_a != 0.0 {
                self.stop_back.insert((seg.a, sid), back_a);
            }
            if back_b != 0.0 {
                self.stop_back.insert((seg.b, sid), back_b);
            }
            let (ra, rb) = cut_back(len, self.node_radius[seg.a.0 as usize] + back_a, self.node_radius[seg.b.0 as usize] + back_b);
            let p0 = pa + dir * ra;
            let p1 = pb - dir * rb;
            // Right-hand traffic. The sim plane maps to world XZ with y up, so the
            // right of a car heading `dir` is (-dir.y, dir.x). The whole lane set is
            // centred on the segment line: backward lanes on the left half, forward
            // lanes on the right half, boundary k at (k - total/2) lane widths.
            let right = Vec2::new(-dir.y, dir.x);
            let total = seg.lanes() as f32;
            let left_edge = -total * 0.5 * LANE_WIDTH;
            let mut ids = Vec::new();
            let first = self.lanes.len() as LaneId;
            // [r34-offroad] A gravel road or dirt track has its own low limit.
            let speed = if seg.is_highway() { HIGHWAY_SPEED } else { seg.surface.speed_limit().unwrap_or(ROAD_SPEED) };
            let (highway, ramp) = (seg.is_highway(), seg.ramp);
            let track = seg.is_track();
            self.has_tracks |= track;
            for i in 0..seg.lanes_fwd {
                let off = right * (left_edge + (seg.lanes_bwd as f32 + i as f32 + 0.5) * LANE_WIDTH);
                let id = self.lanes.len() as LaneId;
                self.lanes.push(Lane::new(vec![p0 + off, p1 + off], LaneKind::Road { segment: sid, forward: true, index: i }, seg.b, speed));
                (self.lanes[id as usize].highway, self.lanes[id as usize].ramp, self.lanes[id as usize].track) = (highway, ramp, track);
                ids.push(id);
            }
            for j in 0..seg.lanes_bwd {
                let off = right * (left_edge + (seg.lanes_bwd as f32 - j as f32 - 0.5) * LANE_WIDTH);
                let id = self.lanes.len() as LaneId;
                self.lanes.push(Lane::new(vec![p1 + off, p0 + off], LaneKind::Road { segment: sid, forward: false, index: j }, seg.a, speed));
                (self.lanes[id as usize].highway, self.lanes[id as usize].ramp, self.lanes[id as usize].track) = (highway, ramp, track);
                ids.push(id);
            }
            // Index 0 is the leftmost lane in both directions.
            let (nf, nb) = (seg.lanes_fwd as LaneId, seg.lanes_bwd as LaneId);
            for (start, n) in [(first, nf), (first + nf, nb)] {
                for k in 0..n {
                    let lane = &mut self.lanes[(start + k) as usize];
                    lane.left = (k > 0).then(|| start + k - 1);
                    lane.right = (k + 1 < n).then(|| start + k + 1);
                }
            }
            self.segment_lanes.insert(sid, ids);
        }

        // [r4] (K4) A street piece too short for lanes (under half a metre:
        // left where a road was split twice at one spot, say where a tunnel
        // passes under a roundabout) has none, and used to cut the road in
        // two there: the ring's lanes ended at one of its nodes and began
        // at the other, with nothing between, so no car or bus could drive
        // round. Its two ends are one junction: the nodes it joins are
        // grouped and their connectors built together, at the first.
        let mut group_of: Vec<u32> = (0..roads.nodes.len() as u32).collect();
        fn root(g: &mut [u32], mut n: u32) -> u32 {
            while g[n as usize] != n {
                g[n as usize] = g[g[n as usize] as usize];
                n = g[n as usize];
            }
            n
        }
        for (sid, seg) in roads.alive_segments() {
            if seg.is_street() && !self.segment_lanes.contains_key(&sid) && !self.swallowed.contains_key(&sid) {
                let (ra, rb) = (root(&mut group_of, seg.a.0), root(&mut group_of, seg.b.0));
                if ra != rb {
                    let (lo, hi) = (ra.min(rb), ra.max(rb));
                    group_of[hi as usize] = lo;
                }
            }
        }
        // [r30-junctions] A swallowed arm's nodes join its junction, which
        // is built at the junction's own node (so the player's rules, found
        // by its position, still find it).
        for &(j, b) in &swallow_joins {
            let (rj, rb) = (root(&mut group_of, j.0), root(&mut group_of, b.0));
            if rj != rb {
                group_of[rb as usize] = rj;
            }
        }
        let mut members: HashMap<u32, Vec<NodeId>> = HashMap::new();
        for n in 0..roads.nodes.len() as u32 {
            let r = root(&mut group_of, n);
            if r != n {
                members.entry(r).or_insert_with(|| vec![NodeId(r)]).push(NodeId(n));
            }
        }
        for (ni, node) in roads.nodes.iter().enumerate() {
            let nid = NodeId(ni as u32);
            if group_of[ni] != ni as u32 {
                continue; // built with its group's first node
            }
            let group: Vec<NodeId> = members.get(&(ni as u32)).cloned().unwrap_or_else(|| vec![nid]);
            let merged = group.len() > 1;
            let approaches: Vec<SegmentId> = if merged {
                let mut v: Vec<SegmentId> = group.iter().flat_map(|&n| roads.streets_at(n)).filter(|s| self.segment_lanes.contains_key(s)).collect();
                v.sort();
                v.dedup();
                v
            } else {
                roads.streets_at(nid).collect()
            };
            if approaches.is_empty() {
                continue;
            }
            if merged {
                let r = group.iter().map(|n| self.node_radius[n.0 as usize]).fold(0.0, f32::max);
                for n in &group {
                    self.node_radius[n.0 as usize] = r;
                }
            }
            let mut incoming: Vec<(LaneId, SegmentId)> = Vec::new();
            let mut outgoing: Vec<(LaneId, SegmentId)> = Vec::new();
            for &sid in &approaches {
                let seg = roads.segment(sid);
                // A piece too short for lanes (under half a metre) has none.
                for &lid in self.segment_lanes.get(&sid).into_iter().flatten() {
                    if let LaneKind::Road { forward, .. } = self.lanes[lid as usize].kind {
                        let end = if forward { seg.b } else { seg.a };
                        let ends_here = if merged { group.contains(&end) } else { end == nid };
                        if ends_here {
                            incoming.push((lid, sid));
                        } else {
                            outgoing.push((lid, sid));
                        }
                    }
                }
            }
            let radius = self.node_radius[ni];
            let mut connectors = Vec::new();
            let lane_index = |l: &Lane| match l.kind {
                LaneKind::Road { index, .. } => index as usize,
                _ => 0,
            };
            let width = |set: &[(LaneId, SegmentId)], seg: SegmentId| set.iter().filter(|&&(_, s)| s == seg).count();
            // [r26-lanepaths] (PT31-24) Where highway lanes split or join,
            // which lanes lead into which: only the nearside lanes take a
            // slip road off, a slip road joins on the nearside.
            let flow = super::diverge::flow_plan(self, roads, &approaches, &incoming, &outgoing);
            for &(inc, inc_seg) in &incoming {
                let approach = approaches.iter().position(|&s| s == inc_seg).unwrap_or(0);
                let (i, n) = (lane_index(&self.lanes[inc as usize]), width(&incoming, inc_seg));
                let d_in = self.heading(roads, inc, true);
                // Exits from this approach, leftmost first, with their turn.
                let mut exits: Vec<(SegmentId, f32)> = Vec::new();
                // [r4-flags-sim] A two-way street that meets only a one-way
                // street pointing into it (Harvey's day-13 flag: "stacked
                // trucks" jittering at a kerb for days) has no way on but
                // back: it turns round there as at a dead end. Lorries that
                // delivered down it were trapped for good.
                let other_exit = outgoing.iter().any(|&(_, s)| s != inc_seg);
                for &(out, out_seg) in &outgoing {
                    if (out_seg == inc_seg && approaches.len() > 1 && other_exit) || exits.iter().any(|&(s, _)| s == out_seg) {
                        continue; // U-turns only at dead ends
                    }
                    let d_out = self.heading(roads, out, false);
                    exits.push((out_seg, d_in.perp_dot(d_out).atan2(d_in.dot(d_out))));
                }
                exits.sort_by(|a, b| a.1.total_cmp(&b.1).then(a.0.cmp(&b.0)));
                let turn = |angle: f32| if approaches.len() <= 2 || angle.abs() < 0.5 { 0 } else if angle < 0.0 { -1 } else { 1 };
                // A connector for every movement into one lane of each exit:
                // a left turn keeps its place counted from the left, a right
                // turn from the right, straight on fans n lanes over m. The
                // lane arrows then permit some of them.
                for &(out, out_seg) in &outgoing {
                    let Some(&(_, angle)) = exits.iter().find(|&&(s, _)| s == out_seg) else { continue };
                    let (j, m) = (lane_index(&self.lanes[out as usize]), width(&outgoing, out_seg));
                    // [r17-roundabouts] An arm narrower than the ring it
                    // joins also reaches the next ring lane in from its
                    // side: a one-lane arm onto a two-lane ring enters
                    // either lane (outer for the first exits, inner for
                    // later ones and U-turns; `apply_roundabouts`).
                    let onto_ring = n < m && !roads.segment(inc_seg).ring && roads.is_compact_ring(roads.segment(out_seg));
                    let planned = flow.as_ref().map(|f| f.allows(inc_seg, i, out_seg, j));
                    let ok = if let Some(p) = planned {
                        p
                    } else {
                        match turn(angle) {
                        -1 => j == i.min(m - 1) || (onto_ring && i + 1 == n && j == i + 1),
                        1 => j == m - 1 - (n - 1 - i).min(m - 1) || (onto_ring && i == 0 && j + 2 == m - (n - 1).min(m - 1)),
                        _ => {
                            let lo = i * m / n.max(1);
                            let hi = ((i + 1) * m).div_ceil(n.max(1)).saturating_sub(1).max(lo);
                            (lo..=hi).contains(&j)
                        }
                    }
                    };
                    if ok {
                        let id = self.push_connector(roads, inc, out, nid, approach, radius, approaches.len());
                        self.lanes[id as usize].turn = turn(angle);
                        self.lanes[id as usize].turnaround = out_seg == inc_seg;
                        connectors.push((id, approach));
                    }
                }
                // [r2-traffic] A U-turn from the leftmost lane of a wide
                // two-way street (2+ lanes each way) at a real junction,
                // into the inner lane going back (into the kerb lane, with
                // its parking and deliveries, the turners stood at the line
                // waiting for room and held their lane: Harvey's avenue at
                // (320, -400) locked up). Driven as a
                // left turn (its phase, its arrow, giving way to oncoming
                // traffic); permitted only at a signalled junction from a
                // lane with a left arrow (`refresh_uturns`). Drivers used
                // to go out and back down the nearest dead end instead (K22,
                // K49, K52).
                if i == 0 && approaches.len() >= 3 && uturn_street(roads, inc_seg) && approaches.iter().all(|&s| !roads.segment(s).is_highway() && !roads.segment(s).ring) {
                    let back = outgoing.iter().filter(|&&(_, s)| s == inc_seg).map(|&(l, _)| l).min_by_key(|&l| lane_index(&self.lanes[l as usize]));
                    if let Some(out) = back {
                        let id = self.push_connector(roads, inc, out, nid, approach, radius, approaches.len());
                        let c = &mut self.lanes[id as usize];
                        (c.turn, c.uturn, c.permitted) = (-1, true, false);
                        connectors.push((id, approach));
                    }
                }
            }
            // Lane arrows for every street arriving at a real junction (not
            // highway ramps: merges and diverges keep every lane open).
            if approaches.len() >= 3 && !approaches.iter().any(|&s| roads.segment(s).is_highway()) {
                for &sid in &approaches {
                    let mut lanes: Vec<LaneId> = incoming.iter().filter(|&&(_, s)| s == sid).map(|&(l, _)| l).collect();
                    if lanes.is_empty() {
                        continue;
                    }
                    lanes.sort_by_key(|&l| lane_index(&self.lanes[l as usize]));
                    let exits = self.exits_of(&lanes);
                    let arrows = default_arrows(lanes.len(), exits, None, None);
                    let idx = self.approaches.len() as u32;
                    for &l in &lanes {
                        self.lanes[l as usize].approach = idx;
                    }
                    self.approaches.push(Approach { node: nid, segment: sid, lanes, exits, arrows: Vec::new(), fixed: false, counts: [0.0; 3], control: Control::Open, paths: None });
                    self.set_arrows(idx as usize, arrows);
                }
            }
            let two_way = approaches.iter().filter(|&&s| roads.segment(s).lanes_fwd > 0 && roads.segment(s).lanes_bwd > 0).count();
            let feeding: Vec<usize> = (0..approaches.len()).filter(|&ap| incoming.iter().any(|&(_, s)| s == approaches[ap])).collect();
            // Direction of each approach away from the junction.
            let here = node.pos;
            let away: Vec<Vec2> = approaches
                .iter()
                .map(|&sid| {
                    let (a, b) = roads.segment_points(self.arm_at(roads, sid, nid));
                    (if a.distance(here) < b.distance(here) { b - a } else { a - b }).normalize_or_zero()
                })
                .collect();
            let mut opposite: Vec<Option<usize>> = vec![None; approaches.len()];
            for &a in &feeding {
                let best = feeding.iter().copied().filter(|&b| b != a).min_by(|&x, &y| away[a].dot(away[x]).total_cmp(&away[a].dot(away[y])));
                if let Some(b) = best.filter(|&b| away[a].dot(away[b]) < -0.85) {
                    opposite[a] = Some(b);
                }
            }
            for a in 0..approaches.len() {
                if opposite[a].is_some_and(|b| opposite[b] != Some(a)) {
                    opposite[a] = None;
                }
            }
            // Mutual opposites share a phase; the rest go alone.
            let mut phases: Vec<Vec<usize>> = Vec::new();
            for &a in &feeding {
                if phases.iter().any(|g| g.contains(&a)) {
                    continue;
                }
                match opposite[a] {
                    Some(b) => phases.push(vec![a, b]),
                    None => phases.push(vec![a]),
                }
            }
            // One incoming approach (or one opposed pair) has nobody to yield to.
            let signalized = default_signalized(approaches.len(), two_way, phases.len());
            self.node_intersection[ni] = self.intersections.len();
            for n in &group {
                self.node_intersection[n.0 as usize] = self.intersections.len();
            }
            let incoming = incoming.iter().map(|&(l, s)| (l, approaches.iter().position(|&a| a == s).unwrap_or(0))).collect();
            let greens = vec![GREEN_SECONDS; phases.len()];
            self.intersections.push(Intersection { node: nid, radius, approaches: approaches.len(), phases, phase: 0, opposite, arrow: 0.0, left_turns: 0, left_wait_sum: 0.0, left_wait_max: 0.0, timer: 0.0, connectors, incoming, signalized, greens, arrow_mode: Default::default(), arrow_len: ARROW_SECONDS, ruled: false, lpi: 0, arms: approaches.clone(), ext: 0.0 });
        }
        for id in 0..self.lanes.len() {
            for k in 0..self.lanes[id].next.len() {
                let next = self.lanes[id].next[k] as usize;
                self.lanes[next].prev.push(id as LaneId);
            }
        }
        for id in 0..self.lanes.len() {
            let l = &self.lanes[id];
            let LaneKind::Connector { node, .. } = l.kind else { continue };
            // (None on a roundabout, whose rules are of lanes and exits one by one:
            // `roundabout`.)
            let ways: Vec<_> = roads.node(node).segments.iter().map(|&s| roads.segment(s)).filter(|s| s.alive).collect();
            let one = |lanes: &[LaneId]| lanes.len() == 1;
            self.lanes[id].joint = ways.len() == 2 && !ways.iter().any(|s| s.ring) && !l.uturn && !l.turnaround && one(&l.prev) && one(&l.next) && one(&self.lanes[l.next[0] as usize].prev);
        }
        crate::prof!("ln.turn_backs", self.clear_turn_backs(roads));
        crate::prof!("ln.ramp_profiles", self.ramp_profiles(roads));
        crate::prof!("ln.roundabouts", self.apply_roundabouts(roads));
        // [r25-buses] Now every junction is known: the lanes straight on
        // over short links (`through_short_link`).
        for ai in 0..self.approaches.len() {
            let a = self.approaches[ai].arrows.clone();
            self.set_arrows(ai, a);
        }
        crate::prof!("ln.signals", self.apply_signals());
        crate::prof!("ln.uturns", self.refresh_uturns());
        crate::prof!("ln.traps", self.mark_traps());
        crate::prof!("lanes.build_conflicts", self.build_conflicts());
    }

    /// [r4-flags-sim] Lanes no vehicle could drive out of again (`trap`):
    /// those that cannot reach the biggest strongly connected part of the
    /// lane graph they are joined to, nor a lane leading nowhere (off the
    /// map, or a one-way dead end) (a two-way street both of whose ends
    /// meet only one-way streets pointing into it). Harvey's city had 50
    /// lorries stranded in two such pockets for weeks, standing on top of
    /// each other at the kerb. Routes never enter one from outside
    /// (`route_search_in`); lane changes count as steps both ways.
    pub(super) fn mark_traps(&mut self) {
        let n = self.lanes.len();
        let succ = |l: usize| -> Vec<usize> {
            let lane = &self.lanes[l];
            lane.next.iter().map(|&x| x as usize).chain(lane.left.map(|x| x as usize)).chain(lane.right.map(|x| x as usize)).collect()
        };
        // Tarjan's strongly connected components, without recursion.
        let mut index = vec![u32::MAX; n];
        let mut low = vec![0u32; n];
        let mut on = vec![false; n];
        let mut comp = vec![u32::MAX; n];
        let mut stack: Vec<usize> = Vec::new();
        let mut counter = 0u32;
        let mut ncomp = 0u32;
        for root in 0..n {
            if index[root] != u32::MAX {
                continue;
            }
            let mut work: Vec<(usize, Vec<usize>, usize)> = vec![(root, succ(root), 0)];
            index[root] = counter;
            low[root] = counter;
            counter += 1;
            stack.push(root);
            on[root] = true;
            while let Some((v, ref ws, k)) = work.last().cloned() {
                if k < ws.len() {
                    work.last_mut().expect("pushed before").2 += 1;
                    let w = ws[k];
                    if index[w] == u32::MAX {
                        index[w] = counter;
                        low[w] = counter;
                        counter += 1;
                        stack.push(w);
                        on[w] = true;
                        work.push((w, succ(w), 0));
                    } else if on[w] {
                        low[v] = low[v].min(index[w]);
                    }
                    continue;
                }
                work.pop();
                if let Some(&(u, _, _)) = work.last() {
                    low[u] = low[u].min(low[v]);
                }
                if low[v] == index[v] {
                    while let Some(w) = stack.pop() {
                        on[w] = false;
                        comp[w] = ncomp;
                        if w == v {
                            break;
                        }
                    }
                    ncomp += 1;
                }
            }
        }
        // Weakly joined parts (islands of road), and the biggest strongly
        // connected component in each: its main network.
        let mut part: Vec<usize> = (0..n).collect();
        fn find(p: &mut [usize], mut x: usize) -> usize {
            while p[x] != x {
                p[x] = p[p[x]];
                x = p[x];
            }
            x
        }
        for l in 0..n {
            for s in succ(l) {
                let (a, b) = (find(&mut part, l), find(&mut part, s));
                if a != b {
                    part[a.max(b)] = a.min(b);
                }
            }
        }
        let mut size = vec![0u32; ncomp as usize];
        for l in 0..n {
            size[comp[l] as usize] += 1;
        }
        let mut main: HashMap<usize, u32> = HashMap::new();
        for l in 0..n {
            let p = find(&mut part, l);
            let c = comp[l];
            let e = main.entry(p).or_insert(c);
            if size[c as usize] > size[*e as usize] || (size[c as usize] == size[*e as usize] && c < *e) {
                *e = c;
            }
        }
        // Lanes that reach their main component: back from it over `prev`
        // and lane changes.
        let mut reach = vec![false; n];
        // A lane that leads nowhere is an end in itself: a road off the
        // map (through traffic leaves there), or a one-way dead end.
        let mut todo: Vec<usize> = (0..n).filter(|&l| self.lanes[l].next.is_empty() || main.get(&find(&mut part, l)) == Some(&comp[l])).collect();
        for &l in &todo {
            reach[l] = true;
        }
        while let Some(l) = todo.pop() {
            let lane = &self.lanes[l];
            for p in lane.prev.iter().map(|&x| x as usize).chain(lane.left.map(|x| x as usize)).chain(lane.right.map(|x| x as usize)) {
                if !reach[p] {
                    reach[p] = true;
                    todo.push(p);
                }
            }
        }
        self.trap = reach.into_iter().map(|r| !r).collect();
    }

    /// [r30-junctions] (PT31-31) A junction whose arms run on as short
    /// pieces (a curving tunnel or street drawn with a node every few
    /// metres) has no room on them: the lanes were cut back to a fraction of
    /// its radius, so on a wide street the kerb lanes of two arms crossed
    /// inside it, and a right turn from the kerb lane began past where the
    /// lane it turned into started. Its connector looped round (Harvey's
    /// tunnel T in DC2: every right turn a loop of 240-260 degrees). Such a
    /// piece, when cutting its lanes back would leave the arm less room than
    /// its kerb lanes need to clear the next arms' (`arm_room`), is taken
    /// into the junction instead: it gets no lanes, its far node joins the
    /// junction's group (built at the junction's node), and the next piece
    /// out ends its lanes where the room ends. Junctions with a highway,
    /// slip road or roundabout are left as they are, and so
    /// is every arm with room enough (nearly all). [r47-small] A level crossing
    /// needs the room up to its stop lines: a street that curves right behind the
    /// track had its lanes end on it, and drivers waited on the rails. [r47-cross]
    /// And a street that comes in on a curve the room out to its crosswalk, to
    /// end its lanes before that as at any junction (`Led`): they drove on over
    /// it and waited at the junction itself. Returns the (junction, node) pairs
    /// to group.
    fn swallow_short_arms(&mut self, roads: &RoadNetwork) -> Vec<(NodeId, NodeId)> {
        self.swallowed.clear();
        self.led.clear();
        let mut joins = Vec::new();
        if self.legacy_arms {
            return joins;
        }
        let streets = |n: NodeId| -> Vec<SegmentId> {
            roads
                .node(n)
                .segments
                .iter()
                .copied()
                .filter(|&s| {
                    let x = roads.segment(s);
                    x.alive && x.is_street()
                })
                .collect()
        };
        let plain = |s: SegmentId| {
            let x = roads.segment(s);
            !x.is_highway() && !x.ramp && !x.ring
        };
        let crossing = |n: NodeId| crate::level_crossing::stop_radius(roads, n).is_some();
        // Nodes already taken into a junction, and by which: two junctions
        // a few short pieces apart never take in the same node (their
        // groups would merge into one junction) nor each other's pieces.
        let mut grouped: HashMap<NodeId, NodeId> = HashMap::new();
        for ni in 0..roads.nodes.len() {
            let j = NodeId(ni as u32);
            let arms = streets(j);
            let track = !arms.is_empty() && crossing(j);
            if arms.len() < 3 && !track || !arms.iter().all(|&s| plain(s)) {
                continue;
            }
            let r_j = self.node_radius[ni];
            let mut need = if arms.len() < 3 { vec![0.0; arms.len()] } else { arm_room(roads, j, &arms) };
            if track {
                for (n, &s) in need.iter_mut().zip(&arms) {
                    *n = n.max(r_j + crate::walk::stop_back(roads, j, s, r_j));
                }
            }
            for (k, &arm) in arms.iter().enumerate() {
                let turns_at = r_j.max(need[k]);
                let walk = (!track).then(|| crate::walk::crosswalk_place(roads, j, arm)).filter(|p| p.on != arm);
                if let Some(p) = walk {
                    // (4 m before the stop line: `walk::stop_back`.)
                    let out = crate::walk::crosswalk_setback(roads, j, arm);
                    need[k] = need[k].max(out - p.back + 0.1).max(out + crate::walk::CROSSWALK_HALF + 0.5 - 4.0);
                }
                let target = if track { need[k] } else { r_j.max(need[k]) };
                let (mut seg, mut near, mut acc) = (arm, j, 0.0f32);
                let mut chain: Vec<SegmentId> = Vec::new();
                loop {
                    let x = roads.segment(seg);
                    let far = if x.a == near { x.b } else { x.a };
                    let room = target - acc;
                    if far == j || room <= 1.0 || walk.is_some_and(|p| p.on == seg) || self.swallowed.contains_key(&seg) || chain.contains(&seg) {
                        break;
                    }
                    let far_streets = streets(far);
                    let Some(next) = far_streets.iter().copied().find(|&s| s != seg) else { break };
                    if far_streets.len() != 2 || crossing(far) || !plain(next) || grouped.get(&far).is_some_and(|&g| g != j) {
                        break;
                    }
                    let (pa, pb) = roads.segment_points(seg);
                    let len = pa.distance(pb);
                    let r_far = self.node_radius[far.0 as usize];
                    // The room left on this piece once `rebuild` shares a
                    // piece too short for both ends' radii.
                    let kept = cut_back(len, room, r_far).0;
                    if acc + kept >= need[k] {
                        break;
                    }
                    chain.push(seg);
                    joins.push((j, far));
                    acc += len;
                    near = far;
                    seg = next;
                }
                // (A keeper that another junction took in: leave the arm be.)
                if chain.is_empty() || self.swallowed.contains_key(&seg) {
                    joins.truncate(joins.len() - chain.len());
                    continue;
                }
                for &(_, n) in &joins[joins.len() - chain.len()..] {
                    grouped.insert(n, j);
                }
                // The piece that keeps its lanes ends them where the room ends.
                if let Some(p) = walk {
                    let mut line = vec![roads.node(j).pos];
                    line.extend(joins[joins.len() - chain.len()..].iter().map(|&(_, n)| roads.node(n).pos));
                    let ends = if p.on == seg { target } else { turns_at } - acc;
                    self.led.insert((seg, near), Led { ends, turns_at, line });
                } else {
                    let r = &mut self.node_radius[near.0 as usize];
                    *r = r.max(target - acc);
                }
                for c in chain {
                    self.swallowed.insert(c, seg);
                }
            }
        }
        joins
    }

    /// [r39-roads] (PT31-5) No way through a junction or a bend turns back
    /// on itself. Where two streets meet at a sharp angle, or a wide street
    /// bends in short pieces, a lane could end past the place where the one
    /// it leads into begins: the path between them then went forward, back
    /// and round (Harvey's roundabout at Cinder Circus: "i see cars do a
    /// 180 to get onto the circle"). The lane ends that much sooner, or the
    /// next one starts that much later; on a short piece of a bending
    /// street the lane slides along into the room its far joint does not
    /// need. All lanes of a street's one direction move together: a car
    /// changing lanes keeps its distance along the lane, so lanes side by
    /// side begin and end level. Only the lanes' ends move: which lane
    /// leads where, and the lanes' numbers, stay.
    fn clear_turn_backs(&mut self, roads: &RoadNetwork) {
        if self.legacy_arms {
            return;
        }
        // What each lane has left to give at its start and its end.
        let limit = |l: &Lane| if l.length <= QUEUE_LANE { LONGEST_CUT } else { (l.length - QUEUE_LANE).clamp(SHORT_CUT, LONGEST_CUT) };
        let mut left: CutBudget = Default::default();
        for l in &self.lanes {
            if let LaneKind::Road { segment, forward, .. } = l.kind {
                left.insert((segment, forward), [limit(l); 2]);
            }
        }
        // (A lane slid along may need the same at its other end: a few
        // rounds, over the ways that still turn back.)
        for _ in 0..3 {
            // How much later each street's lanes of one direction start,
            // and how much sooner they end.
            let mut cuts: std::collections::BTreeMap<(SegmentId, bool), [f32; 2]> = Default::default();
            let way = |id: LaneId| match self.lanes[id as usize].kind {
                LaneKind::Road { segment, forward, .. } => Some((segment, forward)),
                _ => None,
            };
            for l in self.lanes.iter().filter(|l| l.is_connector() && !l.uturn && !l.turnaround) {
                let (Some(&inc), Some(&out)) = (l.prev.first(), l.next.first()) else { continue };
                // (Where the lanes lead on along a curve, between where the turn begins and ends.)
                let (led_in, led_out) = (self.lead(roads, inc, true), self.lead(roads, out, false));
                let turn = &l.points[led_in.len().saturating_sub(1)..l.points.len() - led_out.len().saturating_sub(1)];
                let Some((mut before, mut after)) = turn_back(turn, self.heading(roads, inc, true), self.heading(roads, out, false)) else { continue };
                if !led_in.is_empty() {
                    before = 0.0;
                }
                if !led_out.is_empty() {
                    after = 0.0;
                }
                let (Some(a), Some(b)) = (way(inc), way(out)) else { continue };
                if before > left[&a][1] || after > left[&b][0] {
                    continue;
                }
                let e = cuts.entry(a).or_default();
                e[1] = e[1].max(before);
                let e = cuts.entry(b).or_default();
                e[0] = e[0].max(after);
            }
            if cuts.is_empty() {
                return;
            }
            let mut moved: std::collections::HashSet<LaneId> = Default::default();
            for ((segment, forward), [start, end]) in cuts {
                let l = left.get_mut(&(segment, forward)).expect("a street's lanes");
                *l = [l[0] - start, l[1] - end];
                moved.extend(self.shift_ends(roads, &mut left, segment, forward, start, end, 0));
            }
            for k in 0..self.lanes.len() {
                let LaneKind::Connector { node, .. } = self.lanes[k].kind else { continue };
                let (Some(&inc), Some(&out)) = (self.lanes[k].prev.first(), self.lanes[k].next.first()) else { continue };
                if !moved.contains(&inc) && !moved.contains(&out) {
                    continue;
                }
                let pts = self.way_across(roads, inc, out, self.node_radius[node.0 as usize]);
                self.lanes[k].set_points(pts);
            }
        }
    }

    /// [r40-junction] (PT31-5) The piece of street that runs straight on
    /// from `segment` through the joint `node`, with the same number of
    /// lanes in the direction `forward` travels on `segment`: the piece and
    /// which of its directions that is. A short piece's lanes may slide on
    /// into it (`shift_ends`): Harvey's arm onto the ring at (-781,574) is
    /// a 10 m piece behind a joint, too short for the room its sharp turn
    /// needs, and the slip road onto a junction in the big city two such
    /// pieces; their turns looped round.
    fn straight_on(&self, roads: &RoadNetwork, segment: SegmentId, forward: bool, node: NodeId) -> Option<(SegmentId, bool)> {
        let mut streets = roads.streets_at(node);
        let (s1, s2) = (streets.next()?, streets.next()?);
        if streets.next().is_some() || crate::level_crossing::stop_radius(roads, node).is_some() {
            return None;
        }
        let next = if s1 == segment { s2 } else { s1 };
        if next == segment || !self.segment_lanes.contains_key(&next) {
            return None;
        }
        let (seg, nseg) = (roads.segment(segment), roads.segment(next));
        // Travel goes on away from the node past the far end of this
        // piece, and comes in towards it past the near end.
        let onward = node == if forward { seg.b } else { seg.a };
        let nfwd = (nseg.a == node) == onward;
        let lanes = |s: &crate::roads::Segment, f: bool| if f { s.lanes_fwd } else { s.lanes_bwd };
        if lanes(seg, forward) != lanes(nseg, nfwd) {
            return None;
        }
        // Straight on: the two pieces leave the joint in opposite directions.
        (roads.away_dir(segment, node).dot(roads.away_dir(next, node)) < -STRAIGHT_ON).then_some((next, nfwd))
    }

    /// Where the lanes of `segment` in direction `forward` begin and end,
    /// along `d` from `p`.
    fn lanes_along(&self, segment: SegmentId, forward: bool, p: Vec2, d: Vec2) -> Option<(f32, f32)> {
        let l = self.segment_lanes.get(&segment)?.iter().map(|&l| &self.lanes[l as usize]).find(|l| matches!(l.kind, LaneKind::Road { forward: f, .. } if f == forward))?;
        Some(((l.start() - p).dot(d), (l.end() - p).dot(d)))
    }

    /// Move the start of a street's lanes of one direction on by `start`
    /// and their end back by `end`, keeping `SHORTEST_LANE` of them: where
    /// there is less, the other end gives way, if that is a joint between
    /// two pieces (up to the joint itself, or where the street runs
    /// straight on past it, on into the next piece, whose lanes then give
    /// way in turn: `straight_on`), and what still does not fit is left.
    /// The lanes moved. A cut carried into the next piece is charged to
    /// that piece's budget in `left` (what `clear_turn_backs` lets each
    /// end give), and never takes more than is left of it. `depth` counts
    /// the pieces carried through.
    #[allow(clippy::too_many_arguments)]
    fn shift_ends(&mut self, roads: &RoadNetwork, left: &mut CutBudget, segment: SegmentId, forward: bool, start: f32, end: f32, depth: usize) -> Vec<LaneId> {
        let same_way = |l: &LaneId| matches!(self.lanes[*l as usize].kind, LaneKind::Road { forward: f, .. } if f == forward);
        let lanes: Vec<LaneId> = self.segment_lanes.get(&segment).into_iter().flatten().copied().filter(same_way).collect();
        // (They are laid level, so any one of them speaks for all.)
        let Some(&one) = lanes.first() else { return lanes };
        let seg = roads.segment(segment);
        let (first, last) = if forward { (seg.a, seg.b) } else { (seg.b, seg.a) };
        let joint = |n: NodeId| roads.streets_at(n).count() == 2 && crate::level_crossing::stop_radius(roads, n).is_none();
        let l = &self.lanes[one as usize];
        let (p, q, d, len) = (l.start(), l.end(), l.start_dir(), l.length);
        // The room between each end and its node's middle.
        let room = |n: NodeId, at: Vec2, out: f32| ((roads.node(n).pos - at).dot(d) * out - 0.3).max(0.0);
        let (slack_first, slack_last) = (room(first, p, -1.0), room(last, q, 1.0));
        let spare = (len - SHORTEST_LANE).max(0.0);
        let (mut from, mut to) = (start, len - end);
        let mut carried = Vec::new();
        if start + end > spare {
            if end <= 0.0 && joint(last) {
                // On past the joint, if the street runs straight on and the
                // next piece's lanes give way.
                let mut most = len + slack_last;
                if from + SHORTEST_LANE > most && depth < CARRY_PIECES {
                    if let Some((next, nfwd)) = self.straight_on(roads, segment, forward, last) {
                        let begins = |net: &Self| net.lanes_along(next, nfwd, p, d).map_or(f32::MAX, |(b, _)| b);
                        let budget = left.get(&(next, nfwd)).map_or(0.0, |b| b[0].max(0.0));
                        let push = (from + SHORTEST_LANE + JOINT_GAP - begins(self)).clamp(0.0, budget);
                        if let Some(b) = left.get_mut(&(next, nfwd)) {
                            b[0] -= push;
                        }
                        carried = self.shift_ends(roads, left, next, nfwd, push, 0.0, depth + 1);
                        most = most.max(begins(self) - JOINT_GAP);
                    }
                }
                to = (from + SHORTEST_LANE).min(most).max(len);
                from = from.min(to - SHORTEST_LANE.min(len));
            } else if start <= 0.0 && joint(first) {
                let mut least = -slack_first;
                if to - SHORTEST_LANE < least && depth < CARRY_PIECES {
                    if let Some((prev, pfwd)) = self.straight_on(roads, segment, forward, first) {
                        let ends = |net: &Self| net.lanes_along(prev, pfwd, p, d).map_or(f32::MIN, |(_, e)| e);
                        let budget = left.get(&(prev, pfwd)).map_or(0.0, |b| b[1].max(0.0));
                        let cut = (ends(self) - (to - SHORTEST_LANE - JOINT_GAP)).clamp(0.0, budget);
                        if let Some(b) = left.get_mut(&(prev, pfwd)) {
                            b[1] -= cut;
                        }
                        carried = self.shift_ends(roads, left, prev, pfwd, 0.0, cut, depth + 1);
                        least = least.min(ends(self) + JOINT_GAP);
                    }
                }
                from = (to - SHORTEST_LANE).max(least).min(0.0);
                to = to.max(from + SHORTEST_LANE.min(len));
            } else {
                let k = spare / (start + end);
                (from, to) = (start * k, len - end * k);
            }
        }
        if from.abs() < 0.05 && (to - len).abs() < 0.05 {
            return carried;
        }
        for &id in &lanes {
            let p = self.lanes[id as usize].start();
            self.lanes[id as usize].set_points(vec![p + d * from, p + d * to]);
        }
        carried.extend(lanes);
        carried
    }

    /// [r30-junctions] The piece of an approach's arm that touches `node`:
    /// the street itself, or for an arm with swallowed pieces
    /// (`swallow_short_arms`) the piece at the junction. Directions and
    /// anchors of an approach are taken from it.
    pub fn arm_at(&self, roads: &RoadNetwork, segment: SegmentId, node: NodeId) -> SegmentId {
        let touches = |s: SegmentId| roads.segments.get(s.0 as usize).is_some_and(|x| x.a == node || x.b == node);
        if touches(segment) || self.swallowed.is_empty() {
            return segment;
        }
        roads.streets_at(node).find(|s| self.swallowed.get(s) == Some(&segment)).unwrap_or(segment)
    }

    /// [r30-junctions] The lanes of a street piece: its own, or for a piece
    /// taken into a junction (`swallow_short_arms`) those of the street
    /// arriving in its place. Every lookup of a piece's lanes outside the
    /// build goes through this, so the drive mode, tolls, the road
    /// inspector, kerbs and the rest see lanes on such a piece.
    pub fn lanes_on(&self, segment: &SegmentId) -> Option<&Vec<LaneId>> {
        self.segment_lanes.get(segment).or_else(|| self.segment_lanes.get(self.swallowed.get(segment)?))
    }

    /// [r30-junctions] The street whose lanes stand for `segment`: itself,
    /// or for a piece taken into a junction the street arriving in its
    /// place.
    pub fn lanes_of(&self, segment: SegmentId) -> SegmentId {
        self.swallowed.get(&segment).copied().unwrap_or(segment)
    }

    /// [r47-cross] Does `lane` come to junction `n`, at its own node or one taken into it
    /// (`swallow_short_arms`)?
    pub fn comes_to(&self, lane: LaneId, n: NodeId) -> bool {
        let at = |n: NodeId| self.node_intersection.get(n.0 as usize).copied().filter(|&k| k != usize::MAX);
        self.lanes.get(lane as usize).is_some_and(|l| l.end_node == n || (at(n).is_some() && at(l.end_node) == at(n)))
    }

    /// [r47-cross] Which approach of intersection `k` its arm `arm` is (a piece of street at the
    /// junction itself).
    pub fn approach_of(&self, k: usize, arm: SegmentId) -> Option<usize> {
        let on = self.lanes_of(arm);
        self.intersections.get(k)?.arms.iter().position(|&s| s == on)
    }

    /// [r47-cross] The way on from the end of lane `id` (`end`) in to where the turns of its
    /// junction begin, or from its start back in: along the street as it curves (`Led`). From
    /// the lane on; empty where the lane ends at the junction itself.
    fn lead(&self, roads: &RoadNetwork, id: LaneId, end: bool) -> Vec<Vec2> {
        let lane = &self.lanes[id as usize];
        let LaneKind::Road { segment, forward, .. } = lane.kind else { return Vec::new() };
        let seg = roads.segment(segment);
        let n = if forward == end { seg.b } else { seg.a };
        let Some(led) = self.led.get(&(segment, n)) else { return Vec::new() };
        let (p, at, out) = (if end { lane.end() } else { lane.start() }, roads.node(n).pos, roads.away_dir(segment, n));
        let mut line = led.line.clone();
        line.push(at + out * (p - at).dot(out).max(0.05));
        let line = geom::polyline_from(&line, led.turns_at);
        if geom::path_length(&line) < 0.5 {
            return Vec::new();
        }
        let mut way = geom::offset_polyline(&line, out.perp_dot(p - at));
        way.reverse();
        way[0] = p;
        way
    }

    /// [r47-cross] The way lane `id` runs where it comes to its junction (`end`) or leaves the
    /// one behind it: past the curve, if one lies between.
    fn heading(&self, roads: &RoadNetwork, id: LaneId, end: bool) -> Vec2 {
        let (lane, lead) = (&self.lanes[id as usize], self.lead(roads, id, end));
        match lead[..] {
            [.., a, b] => (if end { b - a } else { a - b }).normalize_or_zero(),
            _ if end => lane.end_dir(),
            _ => lane.start_dir(),
        }
    }

    /// The way from lane `inc` across its junction into lane `out`. [r47-cross] With what either
    /// has to lead on along a curve first (`lead`).
    fn way_across(&self, roads: &RoadNetwork, inc: LaneId, out: LaneId, radius: f32) -> Vec<Vec2> {
        let (mut way, mut on) = (self.lead(roads, inc, true), self.lead(roads, out, false));
        let p_in = way.pop().unwrap_or(self.lanes[inc as usize].end());
        let p_out = on.pop().unwrap_or(self.lanes[out as usize].start());
        way.extend(connector_curve(p_in, self.heading(roads, inc, true), p_out, self.heading(roads, out, false), radius));
        way.extend(on.into_iter().rev());
        way
    }

    pub(super) fn push_connector(&mut self, roads: &RoadNetwork, inc: LaneId, out: LaneId, nid: NodeId, approach: usize, radius: f32, approaches: usize) -> LaneId {
        let (d_in, d_out) = (self.heading(roads, inc, true), self.heading(roads, out, false));
        let pts = self.way_across(roads, inc, out, radius);
        let id = self.lanes.len() as LaneId;
        let through = self.lanes[inc as usize].speed_limit.min(self.lanes[out as usize].speed_limit);
        // Along a highway (past a ramp too) traffic keeps its speed.
        let speed = if through > ROAD_SPEED && d_in.dot(d_out) > 0.9 {
            through
        } else if approaches <= 2 && d_in.dot(d_out) > 0.7 {
            ROAD_SPEED
        } else {
            CONNECTOR_SPEED
        };
        self.lanes.push(Lane::new(pts, LaneKind::Connector { node: nid, approach }, nid, speed));
        self.lanes[id as usize].next.push(out);
        self.lanes[inc as usize].next.push(id);
        id
    }

    /// Give an approach new lane arrows: its lanes' `arrows` and which of
    /// their connectors are permitted.
    /// The lane running the other way beside a single-lane carriageway:
    /// the opposing direction's leftmost lane, beside `lane`'s leftmost.
    pub fn opposing(&self, lane: &Lane) -> Option<LaneId> {
        let LaneKind::Road { segment, forward, index } = lane.kind else { return None };
        if index != 0 {
            return None;
        }
        self.segment_lanes.get(&segment)?.iter().copied().find(|&l| matches!(self.lanes[l as usize].kind, LaneKind::Road { forward: f, index: 0, .. } if f != forward))
    }

    /// The turns the connectors out of `lanes` (an approach) make, as a
    /// `LEFT | STRAIGHT | RIGHT` mask.
    pub fn exits_of(&self, lanes: &[LaneId]) -> u8 {
        // A U-turn rides on the left arrow; it never asks for one.
        lanes.iter().flat_map(|&l| self.lanes[l as usize].next.iter()).filter(|&&c| !self.lanes[c as usize].uturn).fold(0u8, |acc, &c| acc | turn_bit(self.lanes[c as usize].turn))
    }

    /// [r2-traffic] May a car take U-turn connector `c` now: its junction
    /// is signalled and the lane feeding it keeps a left arrow.
    fn uturn_open(&self, c: LaneId) -> bool {
        let lane = &self.lanes[c as usize];
        let LaneKind::Connector { node, .. } = lane.kind else { return false };
        let signalled = self.node_intersection.get(node.0 as usize).and_then(|&k| self.intersections.get(k)).is_some_and(|i| i.signalized);
        // [r26-lanepaths] On an approach set by paths the U-turn is its own path.
        let own = |p: LaneId| match self.approach_lane(p) {
            Some((ai, k)) => match &self.approaches[ai].paths {
                Some(paths) => Some(paths.get(k).is_some_and(|s| s.contains(&self.approaches[ai].segment))),
                None => None,
            },
            None => None,
        };
        signalled && !self.rings.nodes.contains_key(&node) && lane.prev.iter().any(|&p| own(p).unwrap_or(self.lanes[p as usize].arrows & LEFT != 0))
    }

    /// [r2-traffic] Open or close every U-turn connector by its junction's
    /// signals and its lane's arrows (after a rebuild, a junction rule or
    /// new arrows). True when any changed.
    pub fn refresh_uturns(&mut self) -> bool {
        let mut changed = false;
        for c in 0..self.lanes.len() {
            if self.lanes[c].uturn {
                let open = self.uturn_open(c as LaneId);
                changed |= self.lanes[c].permitted != open;
                self.lanes[c].permitted = open;
            }
        }
        changed
    }

    /// The arrows of an approach's lanes, leftmost first. [r25-buses] On
    /// one the player has not set, a lane is also let straight on where
    /// the street ahead is a short link to the next junction and only it
    /// leads to the lane a turn there needs (`through_short_link`).
    pub fn set_arrows(&mut self, approach: usize, mut arrows: Vec<u8>) {
        // [r26-lanepaths] The player's paths decide where they are set.
        if self.approaches.get(approach).is_some_and(|a| a.paths.is_some()) {
            self.apply_paths(approach);
            return;
        }
        self.through_short_link(approach, &mut arrows);
        let Some(ap) = self.approaches.get_mut(approach) else { return };
        if ap.arrows == arrows {
            return;
        }
        ap.arrows = arrows.clone();
        let lanes = ap.lanes.clone();
        for (k, &l) in lanes.iter().enumerate() {
            let a = arrows.get(k).copied().unwrap_or(0);
            self.lanes[l as usize].arrows = a;
            for c in self.lanes[l as usize].next.clone() {
                let bit = turn_bit(self.lanes[c as usize].turn);
                self.lanes[c as usize].permitted = a & bit != 0 && (!self.lanes[c as usize].uturn || self.uturn_open(c));
            }
        }
        self.arrows_version += 1;
    }

    /// [r25-buses] The approach lane at the next junction straight on from
    /// road lane `l` (through bends), if its stop line is within `limit`
    /// metres of `l`'s start.
    fn approach_lane_ahead(&self, l: LaneId, limit: f32) -> Option<LaneId> {
        let mut d = 0.0;
        let mut cur = l;
        for _ in 0..16 {
            let here = self.lanes.get(cur as usize)?;
            d += here.length;
            if d > limit {
                return None;
            }
            if self.ends_at_junction(cur) {
                return Some(cur);
            }
            let [conn] = here.next[..] else { return None };
            d += self.lanes[conn as usize].length;
            cur = *self.lanes[conn as usize].next.first()?;
        }
        None
    }

    /// [r25-buses] Lane arrows over a short link (Harvey's flag 2 of
    /// 2026-12-01: his bus U-turned under the highway at (-671,366)). Two
    /// T junctions 24 m apart at (-631,502) and (-666,501): the first's
    /// left lane was left-only, so going straight on was the right lane's
    /// alone, and the second's left turn was from the left lane only; the
    /// 24 m between is all solid line, so straight on and then left could
    /// not be driven, and the bus went on, round and back by a U-turn.
    /// On an approach the player has not set (not a roundabout's), a lane
    /// with a straight connector is also let straight on when the street
    /// ahead reaches the next junction within `SHORT_LINK` metres and the
    /// lane it leads into there offers a turn that none of the lanes
    /// already straight on lead to.
    fn through_short_link(&self, ai: usize, arrows: &mut [u8]) {
        let Some(ap) = self.approaches.get(ai) else { return };
        if ap.fixed || self.rings.nodes.contains_key(&ap.node) || arrows.len() != ap.lanes.len() || ap.lanes.len() < 2 {
            return;
        }
        // Where each lane's straight connectors lead at the next junction.
        let ahead: Vec<Vec<LaneId>> = ap
            .lanes
            .iter()
            .map(|&l| {
                self.lanes[l as usize]
                    .next
                    .iter()
                    .map(|&c| &self.lanes[c as usize])
                    .filter(|c| c.turn == 0 && !c.uturn && !c.turnaround)
                    .filter_map(|c| c.next.first().and_then(|&out| self.approach_lane_ahead(out, SHORT_LINK)))
                    .filter(|&t| !self.rings.nodes.contains_key(&self.lanes[t as usize].end_node))
                    .collect()
            })
            .collect();
        let offered = |arrows: &[u8]| (0..arrows.len()).filter(|&j| arrows[j] & STRAIGHT != 0).flat_map(|j| ahead[j].iter()).fold(0u8, |acc, &t| acc | self.lanes[t as usize].arrows);
        for k in 0..arrows.len() {
            if arrows[k] & STRAIGHT != 0 || ahead[k].is_empty() {
                continue;
            }
            let need = ahead[k].iter().fold(0u8, |acc, &t| acc | self.lanes[t as usize].arrows);
            if need & !offered(arrows) != 0 {
                arrows[k] |= STRAIGHT;
                // [r26-lanepaths] Never so that lanes cross.
                if arrows_cross(arrows).is_some() {
                    arrows[k] &= !STRAIGHT;
                }
            }
        }
    }
}

#[cfg(test)]
mod laid_tests {
    use super::*;

    /// [r38-edit] The lanes laid on their own and put in place are the
    /// network `rebuild` makes, in everything it holds.
    #[test]
    fn lanes_laid_ahead_are_the_rebuilt_network() {
        let mut w = crate::World::new(crate::WorldConfig::default());
        crate::scenarios::demo_district(&mut w);
        let before = w.traffic.net.clone();
        assert!(before.lanes.len() > 100);
        let mid = w.roads.segment_points(w.roads.alive_segments().next().expect("a road").0);
        w.add_gesture(crate::plan::Gesture::Road { points: vec![mid.0.lerp(mid.1, 0.5), mid.0.lerp(mid.1, 0.5) + Vec2::new(90.0, 70.0)], lanes_fwd: 1, lanes_bwd: 1, curved: false, kind: crate::roads::RoadKind::Street, elevation: Vec::new(), car_only: None });
        w.implement();
        let (mut whole, mut ahead) = (before.clone(), before);
        whole.renew(&w.roads, None);
        ahead.renew(&w.roads, Some(LaneNetwork::laid(&w.roads, ahead.legacy_arms)));
        // (Maps print in any order: sorted.)
        let text = |n: &LaneNetwork| {
            let mut lanes: Vec<_> = n.segment_lanes.iter().map(|(k, v)| (*k, v.clone())).collect();
            lanes.sort();
            let mut back: Vec<_> = n.stop_back.iter().map(|(k, v)| (*k, v.to_bits())).collect();
            back.sort();
            let mut gone: Vec<_> = n.swallowed.iter().map(|(k, v)| (*k, *v)).collect();
            gone.sort();
            format!("{:?} {:?} {lanes:?} {back:?} {gone:?} {:?} {:?} {:?} {:?} {:?} {:?} {:?}", n.lanes, n.intersections, n.approaches, n.node_radius, n.node_intersection, n.trap, n.conflicts, (n.version, n.arrows_version, n.signals_version), (n.tolls, &n.toll_points, n.rail_closed_any, n.has_tracks, n.legacy_arms))
        };
        assert!(text(&whole) == text(&ahead), "the same network");
    }
}
